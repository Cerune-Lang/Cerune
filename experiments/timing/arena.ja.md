# 整数と型付きの番号で分岐先を記録する

[English](arena.en.md) · [計測例の一覧](README.md) · [プログラム](arena_blocks.ceru) · [Arena の使い方](../../docs/design/standard-library.ja.md#arena-と基本ブロックの番号)

ファイルの番号と探索の深さをどちらも整数で表すと、片方を他方の欄に書いても型検査を通ります。要素の型を番号に持たせると何を検出できるでしょうか。まず [Ribuné の読み込み処理](https://github.com/Cerune-Lang/Ribune/blob/adf36e16ef26448f9a8507c361ab71e2ce01909a/src/modules.ceru#L50-L108)で確かめ、次に Cerune の基本ブロックを使って処理時間とメモリ使用量を比べました。

## ファイル番号と探索の深さ

Ribuné の [`station.ceru`](https://github.com/Cerune-Lang/Ribune/blob/adf36e16ef26448f9a8507c361ab71e2ce01909a/examples/station.ceru) は `tide.ceru` と `tower.ceru` を読み込みます。どちらも入口の一つ下、深さ 1 にあります。ファイル番号は順に 1 と 2 です。`tower.ceru` からも `tide.ceru` を読み込むため、ファイルは 3 個、読み込みの関係は 3 件です。

[`adf36e16`](https://github.com/Cerune-Lang/Ribune/blob/adf36e16ef26448f9a8507c361ab71e2ce01909a/src/modules.ceru) の作業用コピーで、探索中のファイルを覚える配列 `stack` の要素を `i64` から `arena::Id<File>` に替えました。ファイルを末尾に加える直前に `next_id` で番号を求め、追加した後でその番号を `stack[depth]` に入れます。

| 試したこと | 整数 | 型付きの番号 |
| --- | --- | --- |
| ファイル番号を正しく保存 | ファイル 3 個、読み込み 3 件 | 同じ結果 |
| 意図的に `stack[depth] = depth;` と書く | 2 番の代わりに再び 1 番を調べ、読み込みを 2 件だけ記録 | 右辺の `depth` で、期待する `Id<File>` と実際の `i64` の型の違いを検出 |

元の実装とファイル番号を型付きにした実装を、HIR・MIR・SSA・VM で比較しました。入力は上の例に加えて、読み込みが循環する 2 例と同じ別名を 2 回指定する 1 例です。ファイルの一覧、参照先、エラーの種類と位置を合わせた 319 バイトの出力が一致しました。比較に使った Ribuné の変更は作業用コピーだけに加えました。Cerune 側には [番号を取り違える試験](../../tests/modules/arena.rs)を加えました。

## 基本ブロックを使った比較

[計測プログラム](arena_blocks.ceru)は [`for_sum.ceru`](../../examples/for_sum.ceru) の MIR にある 9 個のブロックを登録し、行き先を後から書き込みます。番号が大きい方へ進む 6 本と、小さい方へ戻る 4 本があります。両方式とも行き先のない欄を含めて全 18 欄を入力と照合し、`(9, 6, 4)` を表示します。[回帰試験](../../tests/modules/bitset.rs)で行き先をコンパイラの出力と照合しています。

| 操作 | `raw` | `ids` |
| --- | --- | --- |
| 追加する 9 個の番号を求める | `array_len` | `arena::next_id` |
| 書き込み先の 9 個を検査 | 整数と長さを比較 | `arena::contains` |
| 行き先 10 個を検査 | 整数と長さを比較 | `arena::id_at` から `Some` の番号を取り出す |

Cerune が配列の上限を検査するときは、1 ブロックあたり行き先 16 バイト、番号 8 バイト、戻り値用のコピー 16 バイトを数えます。両方式とも 360 バイトで完走し、359 バイトでは `return blocks;` の `blocks` で停止します。[登録済みの試験](Cerune.test.toml)で 4 経路の出力と停止位置を確認できます。

## 実測

[`c243ccab`](https://github.com/Cerune-Lang/Cerune/tree/c243ccab1e5de931a99c2e1b684d1eb8fb114854/experiments/timing) を Windows x64、Ryzen 9 5950X、Rust 1.98.0 の release ビルドで測りました。各欄は `raw` → `ids` の順です。時間は各実行器が使う命令と引数を用意した後から出力文字列ができるまでです。MIR と SSA では実行時の検査も含みます。

| 経路 | 時間（µs） | 確保・再確保（回） | 要求の累計（バイト） | 使用量の最大増分（バイト） |
| --- | ---: | ---: | ---: | ---: |
| HIR | 1,373.75 → 1,734.20 | 2,589 → 3,245 | 1,013,960 → 1,343,491 | 20,941 → 29,652 |
| MIR | 1,232.20 → 1,379.65 | 8,433 → 8,585 | 376,755 → 434,214 | 30,065 → 35,332 |
| SSA | 3,950.95 → 4,161.05 | 28,674 → 29,118 | 3,750,988 → 3,934,351 | 891,510 → 891,510 |
| VM | 339.55 → 433.15 | 248 → 345 | 33,996 → 45,855 | 20,753 → 24,372 |

この入力では、全経路で `ids` の方が長くかかりました。VM では 93.60 µs の差です。型付きの番号を作る処理のほか、関数呼び出しや `Option` から値を取り出す時間も含みます。メモリの 3 欄は Rust のアロケータで数えた値です。

## 再現方法

[時間と確保回数を測る 2 本](README.md#vm-が配列の型を確かめるとき)をビルドします。次は VM で 1 組を測る手順です。`--route` に `hir`、`mir`、`ssa` も指定できます。

```powershell
$src = 'experiments/timing/arena_blocks.ceru'
$expected = New-TemporaryFile
try {
    [IO.File]::WriteAllText($expected.FullName, "(9, 6, 4)`n", [Text.UTF8Encoding]::new($false))
    foreach ($mode in 'raw', 'ids') {
        $options = @('--route', 'vm', '--program', $src, $expected.FullName, '--', $mode)
        ./target/array-time.exe @options
        if ($LASTEXITCODE) { throw 'time' }
        ./target/array-count.exe @options
        if ($LASTEXITCODE) { throw 'count' }
    }
} finally {
    Remove-Item -LiteralPath $expected.FullName
}
```

各起動で 3 回慣らし、10 回計測します。時間は先に測る方式を交互に替えて 6 組、各方式 60 回の中央値です。確保回数とバイト数は専用の計測プログラムで各 10 回とも同じ値でした。
