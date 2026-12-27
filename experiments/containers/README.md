# Ubuntu・Debian・Alpine で同じプログラムを比べる

[English](README.en.md) · [実験一覧](../README.md) · [Native ビルド](../../docs/design/native-build.ja.md)

実行ファイルを別の Linux に持っていったとき、どこまで動くでしょうか。[7 引数の関数を呼ぶ例](../../examples/ir_stages/native_calls.ceru)を使い、コンパイラの起動、生成物のバイト列、リンク、プログラムの出力を順に調べます。通常の開発と CI は従来の手順で進められます。

## 今回分かったこと

2026-12-27、Docker Engine 29.10.2、Linux x86-64、Cerune v0.12.0 の GNU 配布キットで確認しました。表の「同じ出力」は UTF-8 の標準出力が期待値とバイト単位で一致し、終了値が 0 だったことを表します。

| 調べたもの | Ubuntu 24.04.5 | Debian 13.8 | Alpine 3.25.1 |
| --- | --- | --- | --- |
| C ライブラリと GCC | glibc 2.39 / 13.3.0 | glibc 2.41 / 14.2.0 | musl 1.2.6 / 15.2.0 |
| GNU 配布キットの起動 | 成功 | 成功 | GNU ローダー欠落、シェル終了値 127 |
| HIR・MIR・SSA・VM と FFI | 4 経路で一致 | 4 経路で一致 | 実行不可 |
| 保存した IR・VM の読込み | Debian で作った 4 件が一致 | Ubuntu で作った 4 件が一致 | GNU キットを起動できないため対象外 |
| Ubuntu で Object から作った実行ファイルをそのまま起動 | 同じ出力 | 同じ出力 | GNU ローダー欠落、127 |
| 同じ C・ASM・Object から各環境の GCC で作成 | 3 件とも同じ出力 | 3 件とも同じ出力 | 3 件とも同じ出力 |

- Ubuntu と Debian で生成した C・LLVM IR・QBE IL・WAT・ASM・Object はそれぞれ同一でした。LLVM IR・QBE IL・WAT の比較は生成までです。
- Ubuntu でリンクした ELF が要求する `/lib64/ld-linux-x86-64.so.2` は Alpine にありません。起動判定ではファイルの存在と実行属性、ELF の `PT_INTERP`、ローダーの有無、終了値を照合します。[Linux の execve](https://man7.org/linux/man-pages/man2/execve.2.html) はローダーが見つからない場合も `ENOENT` を返します。
- 今回の Object の SHA-256 は `c12ad9957e5f4de1ffb0a189b491c756f6d64b6e36afd61def20e2ef31bdad4e` です。これを Alpine でリンクすると、ローダーは `/lib/ld-musl-x86_64.so.1`、直接の依存先は `libc.musl-x86_64.so.1` に変わりました。結果はこの例に限ります。[正式な配布対象](../../docs/distribution/compiler/README.md)と `build native` の Clang 設定は従来どおりです。
- `cc program.s -lm` を繰り返すと、3 環境とも ELF の文字列表に残る一時 Object 名が変わりました。同じ環境では `.text` と `.rodata` は一致しました。[リンク手順](link.sh)で中間名を `assembled.o` に固定すると、再実行時に実行ファイル全体も一致しました。

## 試す方法

Python 3.11 以上の標準ライブラリと、Linux x86-64 コンテナを実行できるローカルの Docker を使います。Cerune のルートで実行します。以下の `python` は環境に応じて `python3` に読み替えてください。

1. [GNU 配布キット](https://github.com/Cerune-Lang/Cerune/releases/download/v0.12.0/cerune-kit-0.12.0-x86_64-unknown-linux-gnu.tar.gz)を `target/kit.tar.gz` に保存します。先に `target` ディレクトリを用意します。[engine.py](engine.py) がサイズと SHA-256 を確認します。
2. `python -B experiments/containers/compare.py images` が表示する 3 件の [digest 付きイメージ](https://docs.docker.com/engine/containers/run/#image-digests)を、それぞれ `docker pull --platform linux/amd64 <表示された名前>` で用意します。
3. 次のコマンドで、配布キットの起動、4 経路、数学関数、異常停止、生成結果を調べます。

```sh
python -B experiments/containers/compare.py run target/kit.tar.gz target/base.json
```

リンクまで調べる場合は次の 2 行を使います。`prepare` は Dockerfile だけを渡し、OS の配布元から GCC、開発用ヘッダー、binutils を取得します。パッケージは更新されるため、同じ条件を繰り返すときは作成したローカルイメージと ID 一覧を保持してください。

```sh
python -B experiments/containers/compare.py prepare target/compilers.json
python -B experiments/containers/compare.py run target/kit.tar.gz target/linked.json --toolchains target/compilers.json
```

`run` は準備したイメージだけを使います。実行ファイルは開発ツールを追加する前のイメージで試します。前の記録を残すため、比較を繰り返すときは新しい出力名を指定します。判定処理だけを試すには `python -B experiments/containers/test_compare.py -v` を実行します。

## 記録の読み方

| JSON の項目 | 確認できること |
| --- | --- |
| `inputs`、`experiment` | 手順と入力の SHA-256。Cerune の固定例は CRLF を LF に統一し、周辺プロジェクトは元のバイト列を使う |
| `environments` 内の `startup`、`libraries` | OS、イメージ、ローダーと共有ライブラリの指紋。Alpine の起動不可はここに記録する |
| `execution.programs` | ゼロ除算は停止前の2行と node 3、168..183。共有ライブラリを意図的に欠いた場合は出力が空で `ffi-load-failed`、node 1、75..96。どちらも終了値 1 |
| `replay.built_on`、`replay.results` | 保存した OS 名、形式番号、4 ファイルの SHA-256、終了値、標準出力の SHA-256、停止した式の位置 |
| `execution.hypot`、`linked.ffi` | 数学関数、整数と浮動小数点の混合引数、バイト列。4 経路でトレースの有無による出力と、観測した呼出し順・位置・結果を照合 |
| `execution.projects`、`execution.luve_exports_sha256` | `--projects` 指定時のプロジェクトごとの実行数と、Luve が返した全8応答の SHA-256。経路ごとに一連の応答を1件と数える |
| `emitted`、`linked` | 生成物、GCC と ld の版、ELF が指定するローダーと直接必要なライブラリ、実行ファイルと出力の SHA-256 |

[バイト列の例](../../examples/ffi/bytes.ceru)は 4 バイトの成功に続き、2 バイト処理後に C 側が -7 を返します。部分結果と解放結果 0 まで検査します。検査に失敗するとコマンドはエラーで終了し、最後まで確認できた実行だけを JSON に保存します。

## 別の OS に保存ファイルだけを渡す

2026-12-28 に同じ GNU キットで確認しました。Ubuntu と Debian で [型と配列の長さを指定する例](../../examples/generic_functions.ceru)と[関数内で止まる例](../../examples/runtime_failures/function_division.ceru)をそれぞれ IR と VM に保存します。前者は IR 26・VM 21、後者は IR 11・VM 6 を使います。ファイル名と本文を入力と照合しました。同じファイル名と改行を使うと、両 OS で作った 4 件はすべてバイト単位で一致しました。

次に、相手の OS の新しいコンテナにコンパイラと保存した 4 件を渡します。[再実行](replay.sh)では作業場所に元の `.ceru` がないことを確かめます。保存ファイル自体にはソース全文が含まれます。比較記録には出力とファイルの SHA-256 を残します。

- 正常終了する例では、コピー元の「日本語」と変更後の「変更」、NUL・CR・LF を含めて全出力を照合します。
- ゼロ除算の例では、先に表示した `false` と「除算を開始」、終了値 1、ノード 3、UTF-8 のバイト位置 168..183 を確かめます。どちらもソースからの 4 経路と同じ結果です。

## 同じ機械語を 3 環境で実行する

[Sashimi](https://github.com/Cerune-Lang/Sashimi/blob/7aaa7109445df4e8ffdd855e4a4d6f863f1b2a1e/cerune/object_pair.ceru) と [Symnexa](https://github.com/Cerune-Lang/Symnexa/blob/6476125efcd8ba8506657af3359af0057414e809/examples/pc32/pair.ceru) をリンク先のコミットで Cerune と同じ親ディレクトリに置き、上の `prepare` で GCC と binutils を用意します。`--object-pair` はこの 2 件だけで試せます。ほかの作例も照合するときは `--projects ..` を加えます。

```sh
python -B experiments/containers/compare.py run target/kit.tar.gz target/pair.json --toolchains target/compilers.json --object-pair ..
```

Ubuntu と Debian の HIR・MIR・SSA・VM で、Sashimi が `main` と、37 を返す関数を 2 個の ELF Object に書きます。Symnexa は両方の順番で配置し、`main` から関数へのジャンプを書き込みます。表の位置は機械語の先頭から数えたバイト数です。

| 入力順 | `main` | 飛び先 | ジャンプの次の位置からの距離 | 全長 |
| --- | ---: | ---: | ---: | ---: |
| `first.o` → `second.o` | 0 | 16 | +11 | 42 B |
| `second.o` → `first.o` | 32 | 0 | −37 | 37 B |

逆順で誤って 0 から実行すると、関数が直接 37 を返し、ジャンプの誤りを見逃します。そこで [比較処理](object_pair.py) は入力 2 個の SHA-256、Symnexa が表示した入口と距離、機械語の全バイトを確かめます。`execution.object_pair` にその結果を記録します。

次に Ubuntu・Debian・Alpine で、GCC が 2 個を直接リンクした場合と、Symnexa の機械語に Linux の起動処理を付けた場合を比べます。後者は `objcopy` で機械語を `.text` に収め、再抽出して全バイトを照合し、`nm` で `main` の位置を確認します。この例は相対ジャンプだけで動くため、配置先を移しても距離が保たれます。LiseOS 用の高位アドレスは入口の照合に使います。

3 環境 × 2 通りの入力順 × 2 通りのリンクで、12 回とも終了値は 37、標準出力と標準エラーは空でした。`linked.object_pair` に各実行ファイルの SHA-256 と終了値が残ります。Alpine には Ubuntu・Debian で一致した Object と機械語を渡します。

## 周辺プロジェクトで再現する

`run` の末尾に `--projects ..` を追加すると、同じ親ディレクトリにある次の公開プロジェクトから [指定したファイル](projects.py) を読みます。Ubuntu と Debian で各 72 件が通りました。登録テストの総数も検査するため、追試には表のコミットを使います。

| 試したコミット | 4 経路で照合したもの |
| --- | --- |
| [Cordette](https://github.com/Cerune-Lang/Cordette/tree/edf69076ca1faaffb7e060444e3a6684e5ade967) | Discord ライブラリの権限とメンション、8 件 |
| [Paletta](https://github.com/Cerune-Lang/Paletta/tree/1bc84d8dd35bbf33d0c9231abeb7b914144964ac) | JSON、検証結果、Native と WAT の公開関数の比較と入力エラー、配列上限の試験、40 件 |
| [Luve](https://github.com/Cerune-Lang/Luve/tree/82069503a655625dd485fdcbddd404aeddf55839) | ツール入力、不正要求、検索の再開、公開関数の比較結果の読取り、16 件 |
| [Cisa](https://github.com/Cerune-Lang/Cisa/tree/894b6dea7cf9794cfcfd6f6d938cf4a98d351294) | 仮想 CPU の入れ子の呼出し、4 件 |
| [Nerune](https://github.com/Cerune-Lang/Nerune/tree/1e3404adda57a15db3277b187c40089270274793) | 数値計算の検証用出力、4 件 |

[配列の例](https://github.com/Cerune-Lang/Paletta/blob/1bc84d8dd35bbf33d0c9231abeb7b914144964ac/examples/array_space.ceru)には、空白を挟まずに `7` を 4,096 個並べた配列を引数として渡します。各経路で 2 通りの読取り方を選び、成功する配列上限と、そこから 1 バイト減らした場合の停止を調べます。合計 16 件です。`execution.paletta_array_heap` に上限と停止位置が残ります。

| 読み方 | 件数 4096 を出力 | 出力前に `allocation-limit-exceeded` で停止 |
| --- | ---: | ---: |
| 全件保持 | 196,592 B | 196,591 B |
| 1 件ずつ | 8 B | 7 B |

[公開関数 2 件の試験](https://github.com/Cerune-Lang/Paletta/blob/1bc84d8dd35bbf33d0c9231abeb7b914144964ac/Cerune.test.toml)では、同じ標準入力を HIR・MIR・SSA・VM に渡します。配列上限 2,032 B なら `match` と `2` が順に出力され、2,031 B なら全経路が出力前に同じ理由・位置で停止しました。上の 16 件と合わせて 24 件です。`execution.paletta_array_heap.limits.exports` で両方の上限と診断を確認できます。

Windows でも同じ結果でした。[以前の版](https://github.com/Cerune-Lang/Paletta/tree/072cfd822d2470ea866c3c5665e0d152781c3e5e)では、公開関数の一覧全体を切り出すために 5,280 B が必要でした。現在は元の JSON での位置を調べて必要な値を取り出します。ここで測るのは配列に使う上限で、入力文字列には別途メモリを使います。

Luve のディレクトリで `git submodule update --init -- vendor/Paletta` を実行します。試験では依存ロックと許可一覧を確認し、`luve-exports` にテスト用の `native.json` と `wat.json` の読取りを許可します。[MCP の要求](https://github.com/Cerune-Lang/Luve/blob/82069503a655625dd485fdcbddd404aeddf55839/tests/exports.jsonl)に対して、宣言の一致件数、関数名の検索結果が空であること、ファイルの直接参照と検証ツールの呼出しを拒む応答まで、順序とバイト列を照合します。[以前の32件を追試する手順](https://github.com/Cerune-Lang/Cerune/tree/462add099d4f638ec1e42918347468dca288707f/experiments/containers)

入力には確認済みの公開コードを使います。コンテナへの転送は標準入力で行い、各実行は一般ユーザー、読取り専用のルート、[ループバックのみ](https://docs.docker.com/engine/network/drivers/none/)、作業用 [tmpfs](https://docs.docker.com/engine/storage/tmpfs/) 160 MiB、メモリ 768 MiB、1 CPU、64 プロセス、150 秒までです。tmpfs はホストのスワップに書き出される場合があります。実際の Bot や認証情報は使わず、公開テスト用の小さな例に限定します。
