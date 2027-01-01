# 在庫集計のコンパイル時間と実行時間

[English](README.en.md) · [計測の一覧](../README.md) · [在庫を 5 通りに集計する](../../../docs/design/inventory-paradigms.ja.md)

同じ在庫照会でも、初回にはソースの読込みから、作成済みのバイトコードを使う場合は VM の実行から時間を測りたいことがあります。`inventory_stages` は Cerune の Rust API を呼び出し、1 回の試行で各段階にかかった時間を記録します。実行のたびに、4 件の照会への回答を[期待出力](../../../examples/inventory/expected/inventory.stdout)とバイト単位で照合します。

## 比較するプログラム

[6 件の入出庫](../../../examples/inventory/stock.ceru)に、ループ（`loop`）、値からの関数呼び出し（`receiver`）、畳み込み（`fold`）、列ごとの配列（`columns`）、抽出してからの集計（`filter`）を使います。動的配列の上限は[プロジェクトのテスト設定](../../../examples/inventory/Cerune.test.toml)に合わせ、`filter` は 96 バイト、ほかは 0 バイトです。

[構文プロファイル](../../../docs/design/syntax-profile.ja.md)は、同じプログラムを次の 2 通りに整えます。関数本体の式表記は、式で書ける関数に適用します。

| CSV の `profile` | `let` と `infer` | ブロック | 条件の丸括弧 | 関数本体 |
| --- | --- | --- | --- | --- |
| `braces` | 両方を書く | 波括弧 | 付ける | ブロック |
| `indent` | 両方を省く | 字下げ | 省く | 式 |

全 243 設定での出力と桁あふれの検査は[回帰試験](../../../tests/modules/inventory_paradigms.rs)で実行できます。時間を測るときは上の 2 設定を使います。複数の項目が同時に変わるため、差が出た場合は個々の項目を変えて確かめます。

## 実行手順

リポジトリの先頭で実行します。以下の例は `target/inventory-run` を新しく作ります。再度測るときは保存先を変えてください。

```sh
cargo test --locked --example inventory_stages
cargo build --locked --release --example inventory_stages
bench=target/release/examples/inventory_stages
mkdir target/inventory-run
"$bench" check > target/inventory-run/counts.csv
"$bench" measure > target/inventory-run/samples.csv
"$bench" summary < target/inventory-run/samples.csv > target/inventory-run/summary.csv
"$bench" validation > target/inventory-run/validation.csv
"$bench" summary < target/inventory-run/validation.csv > target/inventory-run/check-times.csv
```

PowerShell で[共有キャッシュ](../../../CONTRIBUTING.md)を使う場合は、Cargo の出力から実行ファイルの場所を取得できます。CSV は半角英数字と記号だけなので、Windows PowerShell でも同じ内容で読み返せるよう ASCII で保存します。

```powershell
$build = node scripts/cargo-cache.cjs build --locked --release --example inventory_stages --message-format=json
if ($LASTEXITCODE) { throw 'build failed' }
$bench = ($build | ForEach-Object { $_ | ConvertFrom-Json } | Where-Object {
    $_.reason -eq 'compiler-artifact' -and $_.target.name -eq 'inventory_stages' -and $_.executable
}).executable
$dir = New-Item -ItemType Directory -Path target/inventory-run -ErrorAction Stop
& $bench check | Set-Content "$dir/counts.csv" -Encoding ascii
& $bench measure | Set-Content "$dir/samples.csv" -Encoding ascii
Get-Content "$dir/samples.csv" | & $bench summary | Set-Content "$dir/summary.csv" -Encoding ascii
& $bench validation | Set-Content "$dir/validation.csv" -Encoding ascii
Get-Content "$dir/validation.csv" | & $bench summary | Set-Content "$dir/check-times.csv" -Encoding ascii
```

各コマンドの終了コードが 0 であることを確認します。結果を保存する際は `git rev-parse HEAD`、未コミットの差分の有無、`rustc -Vv`、ビルド設定、OS と CPU、試行順も一緒に記録します。2 版を比べるなら、同じ入力と計測プログラムを使い、各版で同じ出力が得られることを先に確かめます。A → B → B → A のように順番を入れ替えると、先に測った版だけが速くなる傾向にも気付けます。

「Cache in use」と表示されたら、同じキャッシュを使っているビルドやテストの終了後に実行します。

## 記録の読み方

[計測プログラム](main.rs)はプロファイルごとに一時プロジェクトを作り、2 回整形して同じソースになることを確認します。整形、対象一覧の読込み、出力照合、CSV 作成は計時の前後に行います。CI では結果と記録の内容を確かめます。処理時間は端末や負荷に応じて変わります。

| コマンド | 何を調べるか |
| --- | --- |
| [`check`](check.rs) | 未最適化の SSA と各パスの変換記録、実行結果を検証し、両表記で変換件数が一致した 5 方式を出力する |
| [`measure`](timing.rs) | 8 回慣らしてから 40 回計測。2 表記 × 5 方式 ×（生成 9 項目 ＋ 実行 8 項目）× 40 回で 6,800 件。先に実行する経路を入れ替える |
| [`validation`](timing.rs) | `braces` の `loop` で 15 回慣らしてから 90 回計測。5 種類の SSA × 3 種類の呼び出し × 90 回で 1,350 件 |
| [`summary`](summary.rs) | 1 回分の CSV を標準入力から受け取り、件数、下位半分・全体・上位半分の中央値をナノ秒で返す。欠落や重複、未知の項目があればそのデータを示して止まる |

`check` の `instructions` は、関数と入口にある SSA 命令の合計で、各ブロック末尾の分岐や戻りは除きます。`copies` は取り除いたコピー命令の数です。実行中に動的配列の要素を初期化した回数は[VM での配列操作の計測](../inventory.rs)で調べられます。SCCP では値を置き換えた命令をその後に削除する場合があります。`hoisted` は命令をループの外に移した回数で、入れ子のループから同じ命令を何度か移すこともあります。

### `measure` で計時する範囲

`samples.csv` の見出しは `round,profile,method,kind,stage,ns` です。40 回のうち、表記と方式の 10 通りの組み合わせがそれぞれ 4 回ずつ先頭に来ます。各組み合わせで順番を変えるため、4 つのパスは各 10 回、8 つの実行経路は各 5 回、最初に処理されます。

| `kind` と `stage` | 時間に含まれる主な処理 |
| --- | --- |
| `build,load` | 読込み許可の確認、ソースと標準モジュールの読込み、字句・構文解析、名前解決、型検査、定数評価 |
| `build,hir` | 読み込んだ構文木から HIR を作り、所有権の処理を加える。現行の `to_ir()` は型解析と定数評価をここでも行う |
| `build,mir`、`build,ssa`、`build,vm` | それぞれの生成処理と、その中で行う検査。VM 用のバイトコードは HIR から作る |
| `build,ssa-…` | 同じ未最適化 SSA に指定のパスを 1 つ適用。変換前後の検査と変換記録の作成を含む |
| `run` | 作成済みのプログラムを実行器に渡し、出力文字列を受け取るまで。MIR と SSA では実行前の検査を含む |

`summary` の `total` は、その経路で通る処理の時間を**同じ回の中で先に足し**、40 個の合計から中央値と四分位点を求めた値です。たとえば VM は `load + hir + vm + run(vm)`、コピー除去を使う SSA は `load + hir + mir + ssa + ssa-copy-elim-v1 + run(ssa-copy-elim-v1)` です。段階の間にほかの経路の処理が入るため、1 経路だけを続けて実行した場合とは所要時間に差が出ることがあります。CLI の起動や端末への表示は計時の外です。

### 検証した SSA を繰り返し実行する時間

`validation` は `braces` の `loop` から未最適化の `ssa` を作り、これに 4 つのパスを 1 つずつ適用します。`stage` には `ssa` と各パスの名前（`ssa-const-fold-v1`、`ssa-copy-elim-v1`、`ssa-sccp-v1`、`ssa-licm-v1`）が入ります。慣らしの前に 5 種類のプログラムそれぞれで [`ssa_executor::prepare`](../../../docs/design/mir-ssa.ja.md#ssa直接実行) を 1 回呼び、検証を終えたプログラムへの参照を保持します。

[実行手順](#実行手順)の末尾 2 行で、各回の記録を `validation.csv` に、集計結果を `check-times.csv` に保存します。`validation.csv` の見出しは `round,stage,phase,ns` です。各回に次の 3 種類の呼び出しを個別に計時し、所要時間をナノ秒で記録します。

| `phase` | 呼び出し | 計時する範囲 |
| --- | --- | --- |
| `validate` | `mir::ssa::validate(program)` | [元の MIR と SSA の検証](../../../src/mir/ssa/validate.rs)。コピー除去、SCCP、LICM では元の MIR から変換を再現して結果を照合する |
| `run` | `ssa_executor::run(program)` | 毎回プログラム全体を検証し、実行して出力文字列を受け取るまで。`measure` の SSA の実行と同じ呼び出し |
| `prepared` | `prepared.run()` | 検証済みのプログラムに新しいヒープと呼び出しフレームを用意し、先頭から実行して出力文字列を受け取るまで |

15 通りの呼び出しを並べ、先頭を 1 つずつずらして 15 通りの順序を作ります。この順序で 15 回慣らします。計測では、各回の並びを逆にして 15 回、元の向きで 15 回、合わせて 30 回を 3 周します。記録する `round` は 1 ～ 90 で、各呼び出しは先頭から末尾までどの位置にも 6 回ずつ現れます。慣らしを含め、`run` と `prepared` の出力は計時を終えてから照合します。

`check-times.csv` の見出しは `stage,phase,samples,q1_ns,median_ns,q3_ns` です。見出しに続く 15 行には、`stage` と `phase` の組ごとに 90 件の記録から求めた第 1 四分位点、中央値、第 3 四分位点が並びます。コピー除去が再実行に与えた影響を調べるには、`prepared` の行で `ssa` と `ssa-copy-elim-v1` を比べます。毎回検証する場合の時間は同じ `stage` の `run` で確認できます。CLI の `run-mir <file> --ssa` も実行のたびに検証します。

### 検証と再実行の測定例

`braces` の `loop` を Windows x64、Ryzen 9 5950X、Rust 1.98.0 の release ビルドで実行しました。`validation` を 3 回起動し、各回で 90 件から求めた中央値のうち、中央の値を示します。各欄は独立に測った時間です。

| SSA | 検証のみ（ms） | 毎回検証して実行（ms） | 検証済みの再実行（ms） |
| --- | ---: | ---: | ---: |
| `ssa` | 0.629 | 1.010 | 0.393 |
| `ssa-const-fold-v1` | 0.614 | 1.035 | 0.398 |
| `ssa-copy-elim-v1` | 0.892 | 1.240 | 0.314 |
| `ssa-sccp-v1` | 1.063 | 1.477 | 0.391 |
| `ssa-licm-v1` | 0.950 | 1.355 | 0.388 |

元の 527 命令からコピー命令を 183 個取り除くと、再実行は 0.393 ms から 0.314 ms に短縮しました。一方、検証時にはコピー除去をやり直して結果を照合するため、毎回検証すると 1.010 ms から 1.240 ms に増えました。3 回の計測ともこの傾向は同じです。

同じ命令列を繰り返し使う場合は、[Rust API で `prepare` を呼ぶ例](../../../docs/design/mir-ssa.ja.md#ssa直接実行)を参照してください。最初の検証と最適化の時間は `prepared` の計時前にかかります。ソースから 1 回だけ実行する場合は `measure` の生成と実行の合計が目安になります。

### 旧形式での測定例

Windows x64、Ryzen 9 5950X、Rust 1.98.0、release で測った `braces` の `loop` です。表は当時の `measure` の結果で、時間はミリ秒です。

| 経路 | 実行の中央値 | 生成と実行の合計の中央値 | 合計の第 1 ～ 第 3 四分位点 |
| --- | ---: | ---: | ---: |
| HIR | 0.534 | 3.437 | 3.395 ～ 3.502 |
| MIR | 0.482 | 3.643 | 3.612 ～ 3.716 |
| SSA | 0.938 | 5.158 | 5.117 ～ 5.247 |
| バイトコード VM | 0.253 | 3.220 | 3.177 ～ 3.280 |
| SSA、コピー除去後 | 1.126 | 6.854 | 6.783 ～ 6.945 |

この例ではコピー命令を 183 個取り除いた後、検証を含む実行時間が長くなりました。[当時の `validation`](https://github.com/Cerune-Lang/Cerune/blob/37b5f053132496b706d355e15bb6476a1bcf8b7d/experiments/timing/inventory_stages/timing.rs) は 10 回慣らしてから `validate` と `run` を個別に 80 回ずつ測りました。検証だけの中央値は未最適化 0.607 ms、コピー除去後 0.916 ms でした。コピー除去後の検証には、元の MIR から変換を再現して命令の対応を確かめる時間が含まれます。

現行の `summary` でも、見出しが `round,stage,operation,ns` の旧形式の 800 件を集計できます。`run` と `validate` の中央値の差は、異なる呼び出しの記録から求めた値です。再実行にかかる時間は `validation` の `prepared` で直接測れます。
