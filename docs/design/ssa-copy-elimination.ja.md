# SSA で同じ整数や真偽値を何度もコピーする処理を省く

[English](ssa-copy-elimination.en.md) · [実行例](../../examples/ir_stages/ssa_values.ceru) · [実装](../../src/mir/ssa/copy.rs) · [試験](../../tests/ssa_cli/copy.rs)

`choose_and_count(flag, seed)` は、まず `seed` を `total` に代入し、`flag` で分岐します。変換前の SSA は分岐のために `flag` をいったん `v4` にコピーします。SSA では同じ番号の値を後から書き換える命令がないので、分岐で直接 `v0` を読めます。

```text
元の SSA                              ssa-copy-elim-v1
v0 = flag, v1 = seed                  v0 = flag, v1 = seed
  i0  v2 = copy v1
  i1  v3 = copy v2
  i2  v4 = copy v0
  i3  branch v4                         i3  branch v0
      ↓ true                                ↓ true
  i4  v5 = copy v3
  i5  v6 = 2                            i5  v2 = 2
  i6  v7 = binary.Add v5, v6            i6  v3 = binary.Add v1, v2
```

左右の値番号はそれぞれの SSA 内で読みます。たとえば変換前の `v2` は `seed`、変換後の `v2` は整数の `2` です。加算の命令番号 `mir-i6` とソース位置は両方に残ります。

## 実行と観測

```sh
cerune run-mir examples/ir_stages/ssa_values.ceru --ssa
cerune run-mir examples/ir_stages/ssa_values.ceru --ssa --pass ssa-copy-elim-v1
cerune observe examples/ir_stages/ssa_values.ceru --ssa --pass ssa-copy-elim-v1 --lir --target x86_64-unknown-linux-gnu -o target/copies
```

どちらも `14 / 16 / 20 / 10` を 1 行ずつ出力します。最後の 2 行は `10` と `20` を 3 回交換した結果です。次の周回へ渡す 2 つの値は、両方とも交換前の組から読み取ります。

| `target/copies/` 内のファイル | 見るところ |
| --- | --- |
| `program.ssa.txt` | 元の MIR と SSA。例の先頭では `mir-i0` で `v1` を `v2` にコピー |
| `program.copies.json` | 省いた 30 件について関数、ブロック、命令、ソース位置、コピー元と先、変換後の値番号。関数ごとの `value_map[2]` で元の `v2` を引くと、先頭の関数では `1` |
| `program.coalesced.ssa.txt` | 変換後の参照先と、残った命令。値番号は 0 から詰め直す |
| `program.coalesced.mir.txt` | Native に渡す MIR。合流点で値を同時に渡すための一時変数も確認できる |

対象は整数と真偽値の SSA 値です。浮動小数点、配列、文字列のコピーは従来の処理を保ちます。分岐の合流点で受け取る値にも専用の番号を残します。検査時には元の MIR からコピー元をたどり直し、残った命令と使う値の番号を照合します。指定できる変換は一度に 1 つです。

[計測例](../../experiments/timing/copy_swaps.ceru)では、3 回の交換で左右が逆になることを確かめ、1 万回の交換で元に戻ることを各回の計測後に確認します。Windows x64、Ryzen 9 5950X、`cargo build --locked --release --bin cerune --features sqlite,gpu`。通常の SSA とコピー除去後の SSA の実行順を交互に替え、各 5 セット測定しました。1 セットは予備 3 回と計測 10 回です。交換 1 回あたりの平均を各セットで求め、その中央値は **840.33 ns → 377.02 ns** でした。ループの更新と判定を含みます。コンパイルと検算の時間は計測の外に置いています。
