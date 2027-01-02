<div align="center">

<h1><img src="docs/images/assets/banner.png" alt="Cerune" width="960"></h1>

日本語 | [English](README.en.md)

Cerune は、静的型付けの汎用プログラミング言語です。ソースに書いた式がどの命令になり、どの順に実行されたかをたどれます。

[![CI](https://github.com/Cerune-Lang/Cerune/actions/workflows/ci.yml/badge.svg)](https://github.com/Cerune-Lang/Cerune/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/Cerune-Lang/Cerune?label=release)](https://github.com/Cerune-Lang/Cerune/releases/latest)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)](#ライセンス)
[![Prebuilt: Windows, Linux, macOS](https://img.shields.io/badge/prebuilt-Windows%20%7C%20Linux%20%7C%20macOS-555)](https://github.com/Cerune-Lang/Cerune/releases/latest)

[公式サイト](https://cerune.hokutaka.dev/) · [はじめに](https://cerune.hokutaka.dev/guide/getting-started/) · [プログラミング言語の仕組み](https://cerune.hokutaka.dev/how/overview/) · [言語処理系の構成要素索引](https://cerune.hokutaka.dev/internals/components/)

[サンプル](examples/README.md) · [言語仕様](docs/reference/language.ja.md) · [CLI](docs/reference/cli.ja.md) · [設計文書](docs/README.md) · [実験と計測](experiments/README.md) · [ロードマップ](docs/design/language-roadmap.ja.md)

</div>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/readme/divider.dark.svg">
  <source media="(prefers-color-scheme: light)" srcset="docs/images/readme/divider.light.svg">
  <img alt="" src="docs/images/readme/divider.light.svg">
</picture>

## 設計思想と処理の流れ

Cerune では、どの経路で実行しても、同じ入力から同じ結果を得られることを重視しています。コンパイラは名前の参照先や式の型、評価順序を決め、その意味を共通の中間表現 **Cerune IR（HIR）** に記録します。

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/readme/pipeline.ja.dark.svg">
  <source media="(prefers-color-scheme: light)" srcset="docs/images/readme/pipeline.ja.light.svg">
  <img alt="Cerune コンパイラの 3 層構成図。フロントエンド（.ceru ソース、字句解析・構文解析、意味解析・型検査）からミドルエンド（Cerune IR（HIR）、MIR、SSA）を経て、バックエンド（HIR 直接実行・イメージ、バイトコード VM、外部コード生成 C/LLVM/QBE/WAT、MIR 直接実行、x86-64 Native、SSA 直接実行、配列並列計算 CPU/GPU）へ分岐し、横断的な読み取り専用観測（observe、--trace）で元の式へ遡れる" src="docs/images/readme/pipeline.ja.light.svg">
</picture>

<details>
<summary>処理の流れ（テキスト版）</summary>

```text
ソース（.ceru）
  └─ 字句解析・構文解析 → AST → 名前解決・型検査
      └─ Cerune IR（HIR）
          ├─ 直接実行（run）
          ├─ MIR ─┬─ 直接実行（run-mir）
          │       ├─ SSA ─┬─ 直接実行（run-mir … --ssa）
          │       │       └─ 配列並列計算（compute / emit-wgsl）
          │       └─ x86-64 LIR → オブジェクト → リンク
          ├─ バイトコード → VM（run-vm）
          └─ C / LLVM IR / QBE IL / WAT → 外部ツール
```

</details>

数値変換や最適化は明示的に指定します。観測用の API は読み取り専用で、実行の記録から元の式をたどれます。経路を比べるときは、出力に加えて、途中で停止した理由と位置も確かめます。

[コンパイラの設計](docs/design/architecture.ja.md) · [実行記録の読み方](docs/design/observability.ja.md) · [診断と停止条件](docs/design/runtime-diagnostics.ja.md)

## 対応・推奨環境

| 用途 | 対応・推奨環境 |
| --- | --- |
| 配布版 | Windows x64、Linux x64 / ARM64、macOS Apple Silicon（ARM64）。Intel Mac の最終配布版は [v0.11.0](https://github.com/Cerune-Lang/Cerune/releases/tag/v0.11.0) |
| Linux 配布版 | x64・ARM64 は `GLIBC_2.34` を参照します。[インストール前の確認](docs/distribution/compiler/README.md#linux-の-glibc) |
| 基本的な実行（`run` / `run-mir` / `run-vm`） | 各 OS 向けに配布している Cerune 本体だけで実行可能 |
| ソースからのビルド・開発 | Git、Rust / Cargo。リポジトリは `rust-toolchain.toml` で Rust 1.98.0 を指定 |
| コード生成結果のコンパイル・実行 | 経路に応じて Clang / GCC、QBE 1.3、WABT、OS のリンカ・SDK など（[外部ツール](#外部ツール)参照） |

対応する OS と用途ごとの推奨環境を示しています。OS のバージョンや CPU、メモリに関する最低要件は未確定です。生成できるコードの対象は経路ごとに決まります。

## インストール

[v0.13.0 の導入手順](docs/getting-started.ja.md)に沿って、ファイルの照合から最初のアプリの実行まで試せます。 [変更点と旧版からの移行](docs/distribution/v0.13.0-notes.ja.md)

| 環境 | コンパイラ・GUI・作例を導入する方法 |
| --- | --- |
| Windows x64 | [セットアップ](https://github.com/Cerune-Lang/Cerune/releases/download/v0.13.0/Cerune-0.13.0-Setup-x64.exe) と [SHA-256](https://github.com/Cerune-Lang/Cerune/releases/download/v0.13.0/Cerune-0.13.0-Setup-x64.exe.sha256) を取得。照合して起動し、PATH の追加を選ぶ |
| Linux x64・ARM64 / macOS Apple Silicon | [対応キット](docs/getting-started.ja.md#linux-と-macos)を展開し、Bash・Zsh で `./cerune-kit/cerune install --user --path` を実行 |

新しいターミナルで `cerune --version` と `cerune doctor` を実行します。[任意の場所への導入・コンパイラ単体の入手](docs/distribution/compiler/README.md)も選べます。

### 開発版をソースからビルド

Git と Rust / Cargo を使い、`master` ブランチの最新の実装を試せます。

```sh
git clone https://github.com/Cerune-Lang/Cerune.git
cd Cerune
cargo run --locked --quiet -- run examples/floating_point.ceru
```

SQLite と GPU の機能を有効にして開発版をインストールするには、次のコマンドを使います。

```sh
cargo install --locked --path . --features sqlite,gpu
```

## クイックスタート

### ファイルの実行

次の 2 行を `hello.ceru` に保存します。

```cerune
message: = "Hello, Cerune!";
print(message);
```

```sh
cerune run hello.ceru
```

`Hello, Cerune!` と表示されます。`cerune emit-ir hello.ceru` では、コンパイラが `message` の型を `string` と推論したことを確認できます。`cerune run-mir hello.ceru --ssa` と `cerune run-vm hello.ceru` でも同じ文字列が表示されます。

### プロジェクト管理

プロジェクトでは、アプリの名前と入口を `Cerune.toml` に、テストの入力と期待値を `Cerune.test.toml` に登録します。カウンタのひな形を作り、作業ディレクトリに移動します。

```sh
cerune project init my-counter
cd my-counter
```

登録したアプリでは `fn main() -> void` に処理を書きます。ひな形の `count` の入口は `src/main.ceru` です。`--allow-read .` で、コンパイラがこのディレクトリ内のソースを読むことを許可します。

| コマンド | 用途 |
| --- | --- |
| `cerune project list --manifest Cerune.toml` | 登録名と入口の一覧を表示する |
| `cerune project check --manifest Cerune.toml --allow-read .` | 各アプリの入口、読み込むモジュール、型を検査する |
| `cerune project run count --manifest Cerune.toml --allow-read . -- -2` | `count` に `-2` を渡して実行する。出力は `-1` |
| `cerune project test --manifest Cerune.toml --tests Cerune.test.toml --allow-read .` | 登録したテストを実行し、結果を期待値と照合する |

[プロジェクト管理の手引き](docs/design/project-core.ja.md)では、依存関係の確認、ライブラリの利用、アプリのビルドと配布を扱います。

## 実行と出力

`run` はプログラムを実行し、`emit-*` は指定した段階の表現を取り出します。`build` は後で実行するためのファイルを作り、`release` はそのファイルを配布用にまとめます。

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/readme/trace-hello.ja.dark.svg">
  <source media="(prefers-color-scheme: light)" srcset="docs/images/readme/trace-hello.ja.light.svg">
  <img alt="examples/hello.ceru の加算式 count + additional が Cerune IR（HIR）の #5 add.i64 を経由し、MIR/SSA・VM バイトコード・Native や外部コード生成の各命令に同じ NodeId #5 とソース位置で対応づく図" src="docs/images/readme/trace-hello.ja.light.svg">
</picture>

| コマンド（`cerune` に続けて指定） | 得られるもの |
| --- | --- |
| `check` / `fmt` | 構文・型の検査結果 / 整形したソース |
| `run`（`run-ir`） / `run-mir` / `run-mir <file> --ssa` / `run-vm` | HIR・MIR・SSA・VM のいずれかで実行した結果 |
| `emit-ir` / `emit-mir` / `emit-bytecode` | HIR、制御フローを表す MIR、VM 命令を読むためのテキスト |
| `observe` | 同じコンパイルで得たソース、HIR、MIR、注釈付きアセンブリと目録 |
| `emit-c` / `emit-llvm` / `emit-qbe` / `emit-wat` | C ソース、LLVM IR、QBE IL、WebAssembly のテキスト形式 |
| `compute` / `emit-wgsl` | 配列の各位置に同じ関数を適用した結果 / その計算用のシェーダー |
| `emit-lir` / `emit-asm` / `emit-obj` | x86-64 向けの低水準の中間表現、アセンブリ、オブジェクトファイル |
| `build ir` / `build vm` | `--include-sources` と `-o` で命令とソースを保存した JSON ファイル。`run-image ir` / `run-image vm` で実行 |
| `build native` | 指定したターゲット用の実行ファイルと生成・リンクの記録 |
| `release ir` / `release vm` / `release native` | 配布用ディレクトリと照合用の SHA-256 |

[実行経路と配布物](docs/design/owned-routes.ja.md)で保存と読込みの手順を、[生成先と対応環境](docs/design/targets.ja.md)で `--target` の指定と必要なツールを確認できます。

## 機能

### 型

[型システム](https://cerune.hokutaka.dev/types/overview/)は、式が表す値と、その値に使える演算を定めます。例えば `i64` の数値を `f64` に正確に変換するときは、`convert<f64>(value)` と書きます。

| 分類 | 型と使い方 |
| --- | --- |
| 符号付き整数 | `i8`・`i16`・`i32`・`i64` |
| 符号なし整数 | `u8`・`u16`・`u32`・`u64` |
| 浮動小数点数 | `f32`・`f64` |
| 真偽値 | `bool`（`true` / `false`） |
| 文字列 | 不変の UTF-8 文字列 `string`。表示、等値比較、`concat` による連結、バイト数や Unicode スカラー値の個数の取得。`text[i]` で 1 バイトを読む |
| 配列 | `[u8; 4]` は長さ 4 の固定長配列、`[u8]` は長さを変えられる動的配列 |
| [タプル](examples/tuple_bindings.ceru) | `(i64, u8)` に商と末尾の数字の文字コードをまとめて返す |
| [名前付き積型](examples/generic_pairs.ceru) | `type Pair<T> { first: T, second: T }` で 2 個の値に名前を付ける。`Pair<string>` なら両方とも文字列 |
| [直和型](docs/design/sum-types.ja.md) | `enum` で選択肢を定義する。標準の `Option<T>` は値がある場合とない場合、`Result<T, E>` は成功と失敗を表す |
| [関数型](examples/count_matching.ceru) | `fn(i64) -> bool` は整数を受け取って真偽値を返す関数の型。名前付き関数やクロージャを渡せる |
| [型別名](examples/parcel_types.ceru)（開発版） | `type Mass = i64;` で重さを `Mass` と書ける。`i64` と同じ型 |

[型や配列長を引数にする](docs/design/generic-functions.ja.md)と、同じ関数を複数の型や長さで使えます。`void` は値を返さない関数に使います。`borrow` を付けると、関数が呼び出し元の配列を読み取れます。開発版では[配列を持つレコード](docs/design/borrowed-records.ja.md)も借りて、[辞書の索引](docs/design/collection-hash.ja.md)を繰り返し検索できます。

[型の選び方](docs/design/type-choices.ja.md)では、倉庫番号と荷物番号をそれぞれ名前付きの型で表し、取り違えをコンパイル時に見つける例を紹介します。

### 構文プロファイル（Syntax Profile）

同じ宣言に複数の書き方があるとき、プロジェクトで受け付ける表記を `Cerune.toml` の `[syntax]` で選べます。どの表記でも、型の決め方や評価順序は共通です。

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/readme/syntax-profile.ja.dark.svg">
  <source media="(prefers-color-scheme: light)" srcset="docs/images/readme/syntax-profile.ja.light.svg">
  <img alt="Cerune 構文プロファイルの構成図。Cerune.toml の [syntax] で let・infer と開発版の conditions・blocks・function_bodies を独立に設定でき、どの組合せの表記も同一の Cerune IR（HIR）に収束する" src="docs/images/readme/syntax-profile.ja.light.svg">
</picture>

`hello.ceru` の `message: = "Hello, Cerune!";` は `let message: infer = "Hello, Cerune!";` とも書けます。`let` は宣言の先頭に置く語、`infer` は型の推論を示す語です。どちらを省いても宣言には `:` が残ります。プロジェクトでは同じ宣言を `main` 関数の中に書きます。

```toml
[syntax]
let = "required"
infer = "forbidden"
```

この設定に合うのは `let message: = "Hello, Cerune!";` です。どちらの項目も既定は `optional` です。ファイル単体では `cerune fmt hello.ceru --let show --infer hide` で同じ表記を試せます。

公開版でも `if ready` と `if (ready)` のどちらも使えます。開発版では、条件を囲む丸括弧の有無、ブロックの波括弧と字下げ、関数の戻り値の書き方を選べます。例えば `return n * 2;` だけの関数は `fn double(n: i64) -> i64 => n * 2;` と書けます。[構文プロファイルの規則と整形例](https://cerune.hokutaka.dev/syntax/overview/)

### マルチパラダイム

プログラミングパラダイムは、処理の手順やデータの扱い方をどう組み立てるかという考え方です。Cerune では、例えばループの中で関数を呼び、判定の方法だけを引数で取り替えられます。

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/readme/paradigms-bento.ja.dark.svg">
  <source media="(prefers-color-scheme: light)" srcset="docs/images/readme/paradigms-bento.ja.light.svg">
  <img alt="Cerune が対応する 6 つのプログラミングパラダイム（命令型・手続き型、関数型・式指向、オブジェクト指向の考え方、データ指向、宣言的な問い合わせ、並行処理・並列計算）のカード一覧" src="docs/images/readme/paradigms-bento.ja.light.svg">
</picture>

| 考え方 | Cerune での表し方 | 作例 |
| --- | --- | --- |
| 命令型・手続き型 | `mut` の値をループで更新し、手順を関数にまとめる | [繰り返しによる加算](examples/for_sum.ceru) |
| 関数型・式指向 | 関数やクロージャを引数に渡し、`if` 式や `match` 式で値を選ぶ | [判定関数](examples/count_matching.ceru)・[`if` 式](examples/value_selection.ceru) |
| オブジェクト指向の考え方 | 名前付きの型でデータを表し、その値を受け取る関数で操作する。開発版では同じ関数をドット記法でも呼べる | [点の移動（開発版）](examples/point_path.ceru) |
| データ指向 | 項目ごとに配列を持ち、必要な範囲を `borrow` で読む | [倉庫番号と増減の 2 列](examples/lookup_field.ceru) |
| 宣言的な問い合わせ | `std:db` を通じて SQLite に SQL を渡し、必要な行と順序を指定する | [テーブルの件数](examples/sqlite/app/table_count.ceru) |
| 並行処理・並列計算 | 通信の開始後に結果を受け取る。独立に計算できる要素には同じ関数を適用する | [受信の取消](examples/network/scoped_receive.ceru)・[色の並列計算](https://cerune.hokutaka.dev/guide/compute/) |

[パラダイムの組み合わせ](https://cerune.hokutaka.dev/paradigms/overview/)では、同じ問題を異なる方法で解き、評価順やメモリ使用量を比べます。開発版の[在庫を集計する 5 通りの例](docs/design/inventory-paradigms.ja.md)では、記録のない倉庫と増減が 0 の倉庫を見分けます。

### 構文・操作

| 項目 | 主な機能 |
| --- | --- |
| 変数と制御 | 型注釈と型推論、`mut` による再代入、条件分岐、反復、パターン照合 |
| 演算 | 算術・比較・ビット演算、短絡評価、値を保つ数値変換、丸め方と飽和の指定 |
| 関数とモジュール | 再帰、ジェネリクス、`const fn`、`import` による読み込み、`pub` による公開 |
| 値とエラー | `?` で失敗を呼び出し元に返す。`defer` で終了時の処理を予約する。`std:runtime` の `attempt` で対応する演算の失敗を値として受け取る |
| [標準ライブラリ](docs/design/standard-library.ja.md) | 文字列や配列の操作、ファイル、子プロセス、ネットワーク、C 関数の呼び出し。開発版には[辞書と集合](examples/inventory_map.ceru)もある |
| [描画と GUI](examples/gui/README.md) | 2D・3D 描画、入力イベントの処理、CPU と GPU の描画結果の比較 |

[バージョン別の変更点](docs/README.md#バージョン別の変更点) · [開発版の機能と使用例](https://cerune.hokutaka.dev/reference/development/)

## サンプルと開発

| [▶ コンセプトPV「星の一行」（28秒）](https://cerune.hokutaka.dev/examples/gallery/#one-star) | [▶ 環のある惑星を飛ぶ（15秒）](https://cerune.hokutaka.dev/examples/gallery/#rings) |
| --- | --- |
| [![白猫のそばで腕に頬をのせて眠る少女と小さな青い星](docs/images/assets/one-star-sleep.jpg)](https://cerune.hokutaka.dev/examples/gallery/#one-star) | [![環に光が差し込む縞模様の惑星](https://cerune.hokutaka.dev/films/rings.jpg)](https://cerune.hokutaka.dev/examples/gallery/#rings) |

[作品ギャラリー](examples/gallery/README.md)で粒子や波面、ゲーム、テーマ切替のソースと操作方法を紹介しています。

[錦鯉のアニメーション（APNG）](examples/gallery/images/koi-motion.png) · [交差する環（3D）](examples/gallery/images/armillary.png) · [Studio の画面](examples/gallery/images/studio.png) · [CPU で描いた惑星（8K PNG）](https://github.com/Cerune-Lang/Cerune/releases/download/v0.9.1/cerune-planet-8k.png)

リポジトリのルートで次のコマンドを実行できます。

| 操作 | コマンド |
| --- | --- |
| サンプルを一括実行（PowerShell） | `.\scripts\run-examples.ps1` |
| サンプルを一括実行（WSL / Bash） | `bash scripts/run-examples.sh` |
| サンプルを絞り込む | PowerShell：`-Pattern "matrix*.ceru"`、Bash：`--pattern 'matrix*.ceru'` |
| サンプルの期待値を検証 | `cargo test --test examples` |
| fmt・Clippy・全テスト（WSL / Bash） | `bash scripts/test.sh` |

WSL側にもRustが必要です。`.sh`のビルド先は既定で`target/unix`です。

## 外部ツール

Cerune 本体をソースからビルドするときや、出力したコードをコンパイル・リンク・実行するときに使います。

| 外部ツール | 使用する経路 |
| --- | --- |
| Rust / Cargo | Cerune本体をソースからビルド・テストする場合 |
| GCC / Clang | `emit-c` |
| Clang（LLVM IR対応） | `emit-llvm` |
| [QBE 1.3](https://c9x.me/compile/releases.html) | `emit-qbe` |
| [WABT](https://github.com/WebAssembly/wabt)（`wat2wasm`） | `emit-wat` |
| Wasm実行環境（必要なホスト関数を実装） | `emit-wat` の生成物の実行 |
| Clang・対象OSのリンカと開発ライブラリ | `emit-asm` / `emit-obj` のリンク、`build native` |
| Node.js | WasmのJavaScriptホストを使うテスト |

Windows 向けのリンクには MSVC ツールチェーンと Windows SDK、Linux 向けのリンクには C ランタイムの開発ライブラリなどが必要です。`emit-obj` は Cerune に組み込んだアセンブラでオブジェクトファイルを生成します。

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/readme/divider.dark.svg">
  <source media="(prefers-color-scheme: light)" srcset="docs/images/readme/divider.light.svg">
  <img alt="" src="docs/images/readme/divider.light.svg">
</picture>

## このプロジェクトについて

Cerune は個人で開発している実験的な言語です。

### 関連リポジトリ

[Organization一覧](https://github.com/Cerune-Lang) · [各プロジェクトの役割](docs/design/ecosystem.ja.md)

参加時は[行動規範](CODE_OF_CONDUCT.md)をご確認ください。セキュリティ上の問題は[セキュリティポリシー](SECURITY.md)に沿って非公開で報告してください。

## ライセンス

Cerune のソフトウェアには、次のいずれかのライセンスを選べます。

- [MIT License](LICENSE-MIT)
- [Apache License 2.0](LICENSE-APACHE)
