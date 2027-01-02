# ビット集合と真偽値の配列

[English](visited.en.md) · [計測例の一覧](README.md) · [プログラム](visited.ceru) · [ビット集合の使い方](../../docs/design/standard-library.ja.md#ビット集合) · [入れ子の呼び出しの計測](calls.ja.md#vm-が入れ子の呼び出しで使うメモリ)

[ブロックをたどる例](../../examples/reachable_blocks.ceru)では、同じ番号が再び届いたときに、すでに調べた番号を飛ばします。ここでは番号を 0 から順番に 2 周し、初めて記録した件数を 1 周ごとに表示します。4,096 個の場合、1 周目が `4096`、2 周目が `0` です。

## 配列に必要な容量

`flags` は番号ごとに真偽値を 1 個、`bits` は 64 個の番号ごとに `u64` を 1 個使います。Cerune は[配列の上限を検査するとき](../../src/ir/mod.rs#L843-L848)、どちらの型も 1 要素を 8 バイトとして数えます。129 個では最後の 1 ビットのために 3 個目の `u64` が必要です。

| 番号の個数 | 真偽値の個数 | `flags` の最小上限 | `u64` の個数 | `bits` の最小上限 |
| ---: | ---: | ---: | ---: | ---: |
| 129 | 129 | 1,032 B | 3 | 24 B |
| 4,096 | 4,096 | 32,768 B | 64 | 512 B |

最初のコマンドで 129 個のときの成功と、1 バイト足りないときの停止位置を HIR・MIR・SSA・VM で確かめます。続く 2 行で 4,096 個の例を実行できます。どちらの件数でも、表の上限を 1 バイト下げると `array_repeat` で `allocation-limit-exceeded` となり、出力は空です。

```sh
cerune project test --manifest experiments/timing/Cerune.toml --tests experiments/timing/Cerune.test.toml --allow-read experiments/timing --target visited
cerune run-vm experiments/timing/visited.ceru --array-heap-limit 32768 -- flags 4096
cerune run-vm experiments/timing/visited.ceru --array-heap-limit 512 -- bits 4096
```

## 実行時間と使用量

[2 本の計測プログラム](README.md#vm-が配列の型を確かめるとき)をビルドすると、同じソースと期待出力を使って比べられます。次は 4,096 個を VM で測る例です。実行器は `hir`、`mir`、`ssa`、`vm` から選びます。129 個で試すときは、引数と期待出力の両方を 129 に替えます。

```powershell
$src = 'experiments/timing/visited.ceru'
$expected = New-TemporaryFile
try {
    [IO.File]::WriteAllText($expected.FullName, "4096`n0`n", [Text.UTF8Encoding]::new($false))
    foreach ($mode in 'flags', 'bits') {
        $options = @('--route', 'vm', '--program', $src, $expected.FullName, '--', $mode, 4096)
        ./target/array-time.exe @options
        if ($LASTEXITCODE) { throw 'time' }
        ./target/array-count.exe @options
        if ($LASTEXITCODE) { throw 'count' }
    }
} finally {
    Remove-Item -LiteralPath $expected.FullName
}
```

[`8328cf30`](https://github.com/Cerune-Lang/Cerune/tree/8328cf300357588d4283d63cf859392fcfff073d/experiments/timing) を Windows x64、Ryzen 9 5950X の論理プロセッサ 16、Rust 1.98.0 の最適化ビルドで実行しました。[両端キューと同じ手順](deque.ja.md#計測結果)で各条件を 3 回慣らし、10 回の中央値を取りました。以下は他のビルド・試験が終わった後の測定値です。

**実行器 / コマンド全体（ms）**。実行器は各プログラムの命令を準備してから、コマンド全体はプロセスの起動から測ります。

| 経路 | 番号の個数 | `flags` | `bits` |
| --- | ---: | ---: | ---: |
| HIR | 129 | 2.425 / 37.219 | 14.280 / 47.120 |
| HIR | 4,096 | 73.563 / 107.023 | 475.877 / 483.263 |
| MIR | 129 | 1.291 / 35.276 | 5.992 / 42.110 |
| MIR | 4,096 | 27.325 / 62.340 | 172.853 / 209.160 |
| SSA | 129 | 3.362 / 41.428 | 10.354 / 48.595 |
| SSA | 4,096 | 46.006 / 86.320 | 257.103 / 303.220 |
| VM | 129 | 0.609 / 32.728 | 4.164 / 38.769 |
| VM | 4,096 | 17.849 / 52.620 | 128.011 / 165.434 |

**実行器の確保回数 / 開始時から増えた使用量の最大値（バイト）**。メモリの測定には、関数の引数や戻り値、命令の検査に使う領域も含みます。

| 経路 | 番号の個数 | `flags` | `bits` |
| --- | ---: | ---: | ---: |
| HIR | 129 | 4,874 / 15,871 | 27,358 / 21,798 |
| HIR | 4,096 | 147,688 / 206,340 | 860,430 / 24,779 |
| MIR | 129 | 5,221 / 16,314 | 8,584 / 21,710 |
| MIR | 4,096 | 9,190 / 206,783 | 115,695 / 24,691 |
| SSA | 129 | 20,579 / 533,230 | 37,514 / 533,230 |
| SSA | 4,096 | 151,492 / 533,230 | 688,226 / 533,230 |
| VM | 129 | 210 / 13,698 | 8,223 / 14,574 |
| VM | 4,096 | 4,179 / 204,167 | 258,146 / 17,555 |

4,096 個を VM で記録すると、配列の上限は `bits` で 64 分の 1 に、実行器の使用量の最大値は 204,167 バイトから 17,555 バイトになりました。129 個では逆に `flags` が小さく、SSA では両方式で同じ最大値でした。

この入力では 4 経路とも `flags` のほうが短時間で済みました。`bits` は 2 周目の登録済みの番号も含め、毎回 `plan_insert` で語数と番号を検査し、書き込む値と変更の有無を受け取ります。配列の容量に余裕があり、番号を一件ずつ調べる時間を重視する場合は、真偽値の配列から試せます。
