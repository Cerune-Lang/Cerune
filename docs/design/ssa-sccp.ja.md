# 分岐の先まで定数を伝える

[English](ssa-sccp.en.md) · [計測例](../../experiments/timing/packet_samples.ceru) · [回帰試験](../../tests/ssa_cli/sccp.rs)

パケットに入る標本の数を数えます。受け取る形式は実行時まで決まりませんが、どちらの形式でも標本は 6 個です。

```text
             stereo
          はい    いいえ
          ↓          ↓
     channels=2×3    channels=6
          └────┬─────┘
               ↓ どちらから来ても 6
       channels == 6 ?
          ↓ はい       ╳ いいえ
     total += 6       total += 1
```

`--ssa --pass ssa-sccp-v1` を指定すると、コンパイラは最初の分岐を残し、2 番目を「真と記録して加算へ進む」命令に替えます。プログラムが `if` を通るたびに、観測記録には元の条件式の位置と結果が残ります。

## どの計算を省けるか

1. 引数から得た値には「実行時に決まる」、まだ通っていない経路の値には「未判定」と印を付けます。整数と真偽値の式を計算できたら、その値を読む命令を調べ直します。
2. 合流点に届く値が全て同じなら、その値を先へ伝えます。例えばループの初回が 0 でも、次の周回で 1 が届けば判定を「実行時に決まる」に更新します。全ての更新を終えてから命令を書き換えます。
3. 使われなくなった整数・真偽値の定数、スカラーのコピー、合流点の引数を取り除きます。整数と真偽値の比較、論理否定、ビット演算（`~`、`&`、`|`、`^`）も、結果を読む命令が残らなければ省きます。出力、時計、関数呼出し、メモリの確保と解放、失敗し得る演算は残します。例えば `unused: i64 = 5 / 0;` は割り算の位置で停止します。

## 変更箇所を読む

次のコマンドは [定数式を含む例](../../examples/ir_stages/constant_candidates.ceru) から、変換前後の SSA、MIR、LIR、アセンブリを作ります。

```sh
cerune observe examples/ir_stages/constant_candidates.ceru --ssa --pass ssa-sccp-v1 --lir --target x86_64-unknown-linux-gnu -o target/decisions
```

| 調べたいこと | 見る場所 |
|---|---|
| どの値が定数になったか | `program.ssa.txt` で元の値番号を調べ、`program.sccp.json` の同じ関数の `constants` と `replaced` を読む |
| どの分岐を選んだか | `decisions` の `condition` が元の値番号、`taken` が真偽、`origin` がソース位置 |
| 使用先がなくなった命令 | `removed` の `instruction` と `value` が元の番号、`origin` がソース位置、`reason` は `unused-scalar`。到達できないブロック全体は `block_map` で確認 |
| 何が消えたか | `block_map` と `value_map` を元の番号で引く。`null` は削除、数値は `program.simplified.ssa.txt` での番号 |

関数ごとに元の MIR から変換を再計算し、命令・飛び先・ソース位置を照合します。Rust からは `IrRoute::SsaSccpV1` でこの経路を選べます。

## 計測の読み方

```sh
cerune run-mir experiments/timing/packet_samples.ceru --ssa
cerune run-mir experiments/timing/packet_samples.ceru --ssa --pass ssa-const-fold-v1
cerune run-mir experiments/timing/packet_samples.ceru --ssa --pass ssa-sccp-v1
```

| 選んだ処理 | 1 パケットあたり | 起動から終了まで | 観測できた最大ワーキングセット |
|---|---:|---:|---:|
| 元の SSA | 1,108.75 ns | 182.45 ms | 9,554 KiB |
| 同一ブロックの定数畳み込み | 1,108.00 ns | 177.31 ms | 9,696 KiB |
| 合流点を通る定数伝播 | 849.56 ns | 156.75 ms | 9,786 KiB |

Windows x64、Ryzen 9 5950X、`cargo build --locked --release --features sqlite,gpu --bin cerune`。1 万パケットの集計を予備 3 回、計測 10 回行い、毎回 6 万個を確認します。プログラム内の時計で得た 10 回の合計を 10 万で割ると 1 パケットあたりの時間です。実行順を交互に反転させ、6 セットの中央値を取りました。

右 2 列は同じ手順でもう 6 セット実行した中央値です。外から起動・コンパイル・検算・終了を含めて測り、約 1 ms ごとにプロセスの最大ワーキングセットを読みました。終了直前の増加を取りこぼす場合があります。この例では 1 周の時間が約 23% 減り、最大ワーキングセットは 232 KiB 増えました。

## パケットの優先度を使わないとき

[受信数を数える例](../../experiments/timing/packet_flags.ceru)では、詳細表示が無効なら `priority` を読む命令が消えます。優先度を求める `(i & mask) != 0` も省けます。集計に使う `i & 1` は残ります。

```sh
cd experiments/timing
cerune project check --manifest Cerune.toml --allow-read .
cerune project test --manifest Cerune.toml --tests Cerune.test.toml --allow-read .
cerune project run packet-flags --manifest Cerune.toml --allow-read . --route ssa-sccp-v1
```

[登録テスト](../../experiments/timing/Cerune.test.toml)は、HIR・MIR・SSA・変換後の SSA・VM で同じ時刻列を使います。17 個のうち 8 個を数え、時刻が 0 と 77 なら差は 77 です。時刻が 0 しかなければ 8 の出力後に 22 行 23 列で停止します。

最後のコマンドは実時計を使います。Windows x64 の同じ端末で、変更前 (`affe1ac8`) と変更後を `cargo build --locked --release --bin cerune` で作りました。毎回 1 万個を 3 回予備実行し、続く 10 回で各 5 千個を確認します。実行順を交互に入れ替えた 8 組の中央値です。

| 同じ `ssa-sccp-v1` を指定 | 変更前 | 変更後 |
|---|---:|---:|
| 1 パケット | 1,381.46 ns | 938.95 ns |
| 起動から終了まで | 244.32 ms | 191.30 ms |
| 最大ワーキングセット | 10,966 KiB | 10,942 KiB |

メモリは別の 8 組で約 1 ms ごとに読みました。24 KiB の差は測定値のばらつきの範囲です。
