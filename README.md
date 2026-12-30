<div align="center">

<h1><img src="docs/images/assets/banner.png" alt="Cerune" width="960"></h1>

日本語 | [English](README.en.md)

Cerune は実験的な静的型付けの汎用プログラミング言語です。ソースの式がどの命令になったかをたどり、複数の実行器や生成コードで計算結果と停止位置を比べられます。

[![CI](https://github.com/Cerune-Lang/Cerune/actions/workflows/ci.yml/badge.svg)](https://github.com/Cerune-Lang/Cerune/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/Cerune-Lang/Cerune?label=release)](https://github.com/Cerune-Lang/Cerune/releases/latest)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)](#ライセンス)
[![Prebuilt: Windows, Linux, macOS](https://img.shields.io/badge/prebuilt-Windows%20%7C%20Linux%20%7C%20macOS-555)](https://github.com/Cerune-Lang/Cerune/releases/latest)

[型・用途別サンプル](examples/README.md) · [言語仕様](docs/reference/language.ja.md) · [CLI](docs/reference/cli.ja.md)  
[設計文書](docs/README.md) · [実験と計測](experiments/README.md) · [今後の計画](docs/design/language-roadmap.ja.md) · [Primerからの移行](docs/design/naming.ja.md)

</div>

## 対応・推奨環境

| 用途 | 対応・推奨環境 |
| --- | --- |
| 配布版 | Windows x64、Linux x64 / ARM64、macOS Apple Silicon（ARM64）。Intel Mac の最終配布版は [v0.11.0](https://github.com/Cerune-Lang/Cerune/releases/tag/v0.11.0) |
| Linux 配布版 | x64・ARM64 は `GLIBC_2.34` を参照します。[インストール前の確認](docs/distribution/compiler/README.md#linux-の-glibc) |
| 基本的な実行（`run` / `run-mir` / `run-vm`） | 対応する配布版のCerune本体。Clang・Node.js・WABTは不要 |
| ソースからのビルド・開発 | Git、Rust / Cargo。リポジトリは `rust-toolchain.toml` で Rust 1.98.0 を指定 |
| コード生成結果のコンパイル・実行 | 経路に応じたClang / GCC、QBE 1.3、WABT、OSのリンカ・SDKなど（[外部ツール](#外部ツール)参照） |

※ これは配布対象と用途別の推奨構成です。最低OSバージョンやCPU・メモリ容量の動作保証ではありません。生成バックエンドの対応ターゲットは経路により異なります。

## インストール

[v0.13.0 の導入手順](docs/getting-started.ja.md)に沿って、ファイルの照合から最初のアプリの実行まで試せます。 [変更点と旧版からの移行](docs/distribution/v0.13.0-notes.ja.md)

| 環境 | コンパイラ・GUI・作例を導入する方法 |
| --- | --- |
| Windows x64 | [セットアップ](https://github.com/Cerune-Lang/Cerune/releases/download/v0.13.0/Cerune-0.13.0-Setup-x64.exe) と [SHA-256](https://github.com/Cerune-Lang/Cerune/releases/download/v0.13.0/Cerune-0.13.0-Setup-x64.exe.sha256) を取得。照合して起動し、PATH の追加を選ぶ |
| Linux x64・ARM64 / macOS Apple Silicon | [対応キット](docs/getting-started.ja.md#linux-と-macos)を展開し、Bash・Zsh で `./cerune-kit/cerune install --user --path` を実行 |

新しいターミナルで `cerune --version` と `cerune doctor` を実行します。[任意の場所への導入・コンパイラ単体の入手](docs/distribution/compiler/README.md)も選べます。

### 開発版をソースからビルド

Rust/Cargoがあれば、`master`ブランチの最新の実装をソースからビルドして試せます。

```sh
git clone https://github.com/Cerune-Lang/Cerune.git
cd Cerune
cargo run --quiet -- run examples/floating_point.ceru
```

ソースからインストールする場合：

```sh
cargo install --locked --path . --features sqlite,gpu
```

## クイックスタート

インストールしたら、作業ディレクトリに `hello.ceru` というファイルを作成します。

```cerune
print("Hello, Cerune!");
```

```sh
cerune run hello.ceru
```

`Hello, Cerune!` と表示されれば成功です。基本的なIR・MIR・VM実行には、Cコンパイラなどの外部ツールは必要ありません。

### 実行経路を比較する

以下はリポジトリ内のサンプルを使います。`examples/` があるディレクトリで実行してください（必要なら上記の手順でリポジトリをクローンします）。

```cerune
print("Hello, Cerune!");
a: f32 = 0.1 + 0.2;
b: f64 = 0.1 + 0.2;
print(a);
print(b);

limit: u8 = 255;
unused: u8 = limit + 1;
print(99);
```

```sh
cerune run examples/runtime_failures/hello_cerune.ceru
cerune run-mir examples/runtime_failures/hello_cerune.ceru
cerune run-mir examples/runtime_failures/hello_cerune.ceru --ssa
cerune run-vm examples/runtime_failures/hello_cerune.ceru
cerune emit-ir examples/runtime_failures/hello_cerune.ceru
```

最初に`Hello, Cerune!`と型ごとの計算結果を表示します。どの実行経路でも、使われない`unused`の加算で`integer-overflow`となり、`99`は表示されません。

[標準出力・診断・記録を照合する](docs/design/runtime-diagnostics.ja.md)手順で、停止した式をたどれます。

開発中は`cerune`を`cargo run --quiet --`に置き換えられます。

### プロジェクト管理

1. `cerune project init my-counter` でカウンタを作成し、`cd my-counter` で移動します。
2. `src/main.ceru` の `fn main() -> void` に処理を書きます。アプリ名と入口は `Cerune.toml` の `[targets.count]`、テストの入力と期待値は `Cerune.test.toml` にあります。

ひな形は次のコマンドで試せます。`--allow-read .` は、コンパイラがこのディレクトリの宣言済みソースを読むための許可です。

| コマンド | 用途 |
| --- | --- |
| `cerune project list --manifest Cerune.toml` | 登録名と入口を一覧表示する |
| `cerune project check --manifest Cerune.toml --allow-read .` | 全ターゲットの入口・import・型を検査する。`--sources` で読み込んだファイルと SHA-256 を表示 |
| `cerune project graph count --manifest Cerune.toml --allow-read .` | `count` の各 import が参照するファイルと標準モジュールを表示する |
| `cerune project plan count --manifest Cerune.toml` | `count` の入口・読取り範囲・実行経路を表示する |
| `cerune project run count --manifest Cerune.toml --allow-read . -- -2` | `count` に `-2` を渡して起動する。出力は `-1` |
| `cerune project build native count …` | 登録したアプリをビルドする。`--plan` で入口・対象・リンカ・出力先を確認できる。[実行例](docs/design/project-core.ja.md) |
| `cerune project test list --manifest Cerune.toml --tests Cerune.test.toml` | テスト名と対象の入口を一覧表示する |
| `cerune project test plan --manifest Cerune.toml --tests Cerune.test.toml` | 各テストの引数・入力・実行経路・期待値を表示する |
| `cerune project test --manifest Cerune.toml --tests Cerune.test.toml --allow-read .` | テストを実行し、出力・終了結果・停止位置を期待値と照合する |
| `cerune project release plan` → `verify` → `package` | 配布するアプリを選び、必須テストと実行ファイルを検証。展開後の出力も照合する |

[温度変換ライブラリ](examples/project_dependencies/packages/temperature/Cerune.toml)のように、ライブラリを配布・利用する場合は次のコマンドも使えます。

| コマンド | 用途 |
| --- | --- |
| `cerune project pack --manifest Cerune.toml --allow-read . -o lib.cerupkg` | 公開ライブラリとそこから読むソースを1ファイルに梱包する |
| `cerune project catalog --allow-read . -o index.json lib.cerupkg` | パッケージ名・版・SHA-256 を一覧にして、利用する版を選べるようにする |
| `cerune project fetch --allow-registry <一覧のURL> …` | HTTPS 配布元から名前と版の条件で選び、照合したパッケージを保存する |
| `cerune project lock --manifest Cerune.toml --allow-read . -o Cerune.lock` | 新しいロックファイルに依存の版・ソースの SHA-256 を記録する |

[設定ファイルの書き方とテストの判定例](docs/design/project-core.ja.md)

## 実行と出力

フロントエンドは `value: i64 = 42;` と `let value: i64 = 42;` を同じ変数宣言として読み取ります。宣言には `:` を書きます。[ソース整形](docs/design/formatting.ja.md)では `let` と `infer` の表記を選べます。

どちらの書き方でも `emit-ir` で宣言の型と初期値を確認できます。`run` はそのIRを直接実行し、各バックエンドは共通のIRからバイトコードやC、LLVM IRなどを生成します。

| コマンド | 結果・成果物 | 用途・対象 |
| --- | --- | --- |
| `build ir` / `build vm` | ソースを含む保存ファイル | `--include-sources` と `-o` で保存。[対応するプログラム](docs/design/owned-routes.ja.md) |
| `run-image ir` / `run-image vm` | 保存した命令の実行 | [元のソースと出力を比較](experiments/README.md) |
| `build native` | 実行ファイル・生成過程・リンク記録 | Windows/Linux targetとClangパスを明示 |
| `release native` | 配布ディレクトリ・依存条件・SHA-256 | 成功済みbuildを再生成せず梱包 |
| `fmt` | ソース整形 | コメントと表記の保持、`--check` で差を検査、`--write` で保存 |
| `check` | 構文・型検査 | Ceruneソース（`.ceru`）を検証 |
| `run` / `run-ir` | IR直接実行 | Ceruneソース（`.ceru`）を共通IRから実行 |
| `run-mir` | MIR実行 | 制御フローへ変換して比較。`--ssa`でSSAを直接実行 |
| `run-vm` | VM実行 | Ceruneソース（`.ceru`）を実行 |
| `emit-sources` | ソース一覧（JSON） | 読み込んだファイル名・本文を出力 |
| `emit-ir` | Cerune IR（`.ceir`） | 型・演算を確認 |
| `observe` | sources・HIR・MIR・注釈付きASMとmanifest | 同一コンパイルを保存（target必須）。`--ssa`でSSA経由、`--lir`でLIRも保存 |
| `emit-mir` | MIRの観測テキスト | 一時値・分岐・所有操作・出自。`--ssa`で元MIRとSSAを表示 |
| `emit-lir` | Native LIRの観測テキスト | target必須。命令・frame・ABI・出自。`--ssa`でSSA経由 |
| `emit-bytecode` | bytecodeテキスト（`.cebc`） | 命令列を確認 |
| `emit-c` | C（`.c`） | GCC / Clangなど |
| `emit-llvm` | LLVM IR（`.ll`） | LLVM / Clang、Windows / Linux x86-64 |
| `emit-qbe` | QBE IR（`.ssa`） | QBE 1.3、Windows x64 / Linux x86-64（明示ターゲット） |
| `emit-wat` | WebAssembly Text（`.wat`） | WebAssembly用ツールとホスト |
| `emit-asm` | アセンブリ（`.s`） | Windows / Linux x86-64。`--ssa`でSSA経由を選択 |
| `emit-obj` | ELF / COFFオブジェクト（`.o` / `.obj`） | 外部リンカ。`--target`・`-o`必須、`--ssa`対応 |

テキストは標準出力へ、`-o`でファイルへ保存します。LLVM・QBEは`--target`が必須です。WATは出力・診断用のホスト関数を使います。

## 機能

### 型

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
| [型の別名](examples/parcel_types.ceru)（開発版） | `type Mass = i64;` で重さを `Mass` と書ける。`i64` と同じ型 |

[型や配列長を引数にする](docs/design/generic-functions.ja.md)と、同じ関数を複数の型や長さで使えます。`borrow` は配列を借りて読む引数に、`void` は値を返さない関数に使います。

[型の選び方](docs/design/type-choices.ja.md)では、倉庫番号と荷物番号の取り違えをコンパイル時に見つける例を試せます。

### 構文・操作

| 機能 | 対応内容 |
| --- | --- |
| 変数 | 型を指定するか、`infer` または `: =` で推論。既定は再代入不可、`mut`で再代入可 |
| 演算 | 算術・剰余・比較・ビット演算、論理否定、短絡評価。複合値の`==`・`!=` |
| 数値変換 | `convert<T>(x)` / `T(x)`で値を保持。整数化は丸め方と飽和を明示して選択 |
| 構造体 | 名前付きの型、フィールド参照・既定値、部分変更で新しい値を作る更新式、入れ子、値コピー |
| 直和型 | 型引数を持つ `enum`、`std:option` と `std:result`、網羅的な`match`文・式、`if`ガード |
| 配列 | 固定長配列（長さに定数も指定可）、`array_len`で要素数取得、入れ子、要素の参照・更新、値コピー |
| 動的配列 | `[T]`、`array_copy`・`array_copy_range`・`array_repeat`・`array_append`、[容量の予約と追加](examples/dynamic_arrays/reserve_retry.ceru)、独立コピー、表示・比較、範囲の借用反復 |
| 関数 | 型付き引数・戻り値、`void`、`return`、型・配列長のパラメーター、直接・相互再帰。複合値の受け渡し、`borrow a[start .. end]` による配列範囲の読み取り |
| 実行開始 | トップレベル実行文、または`fn main() -> void`（併用不可） |
| 制御構文 | `if` / `else`、`while`・`for`・配列の`for … in`、`break` / `continue` |
| 定数 | 型付き`const`、コンパイル時評価、`pub const`で共有 |
| モジュール | 明示的なimport、名前空間、`pub`による公開、`pub import`による再エクスポート |
| 標準操作 | `std:io`の行入力、`std:env`の引数取得、`std:num` の全8整数型と `std:num::float` の `f32`・`f64` の10進読取り、`std:fs`の読取り・新規保存（Windows/Linux、明示した作業ディレクトリ） |
| バイト列と C 関数（v0.8.0） | 配列のフィールドを借りて `std:bytes` で検索。`extern "C"` と `std:ffi` で登録した関数を呼び、処理数と解放結果を確認。[実行例](docs/distribution/v0.8.0-notes.ja.md) |
| 外部接続（v0.7.0） | SQLiteではSQLに値をバインドしてトランザクションを実行。TCPは登録名で接続・待受け・送受信。接続先と許可は起動時に指定。[SQLite](docs/design/sqlite.ja.md)・[TCP](docs/design/tcp-client.ja.md) |
| [TLS 接続と HTTPS GET](docs/design/secure-clients.ja.md) | 実行者が IP・証明書の名前・上限を設定。接続結果と転送量を呼出し位置から確認。`tls` を有効にしてソースからビルド。 |
| 表示・診断 | `print(expr);`（複合値も可）、エラーの理由・ソース位置・停止前の出力 |
| [並列計算](docs/design/compute.ja.md) | [色の合成・熱拡散](examples/compute/cells.ceru)を CPU と GPU で計算。元の式から WGSL をたどり、数値と失敗位置を照合 |
| [描画と GUI](examples/gui/README.md) | 2D・3D 描画と入力。ネイティブ版で [CPU と GPU の画素を照合](docs/design/gpu-rendering.ja.md)し、[RGB を連続出力](docs/distribution/v0.9.2-notes.ja.md) |
| [非同期処理](docs/design/async-io.ja.md) | 子プロセスと TCP 送受信の開始・取消・結果取得。HIR・MIR・SSA・VM で実行。v0.13.0 では[子プロセスの最初の1行を読むアプリ](docs/design/owned-routes.ja.md#保存したアプリで子プロセスの起動を確認する)も保存可能 |

**計算の規則：** 暗黙の数値変換はありません。整数の桁あふれ、不正な整数除算、範囲外参照、正確な変換で値を保てない場合や、丸め後に範囲を超える場合は停止します。飽和を明示すると型の端へ収めます。浮動小数点計算には丸めがあります。

**失敗を値で受け取る**　`import "std:runtime" as rt;` で使える `rt::attempt` は[整数演算・シフト](examples/runtime_arithmetic.ceru)、[除算](examples/runtime_capture.ceru)、[整数変換](examples/runtime_conversion.ceru)・[浮動小数点変換](examples/runtime_float.ceru)、配列の[読み取り](examples/runtime_index.ceru)・[代入](examples/runtime_assignment.ceru)・[スライス](examples/runtime_slice.ceru)の失敗理由と位置を返します。数値や[真偽値](examples/runtime_boolean.ceru)を返す式で使えます。

### 各版で加わった例

リポジトリのルートで、配布版は `cerune run ファイル名`、開発版は `cargo run --quiet -- run ファイル名` で実行できます。

| 追加した版 | 試すこと | 結果の見方 |
| --- | --- | --- |
| [v0.12.0](docs/distribution/v0.12.0-notes.ja.md) | [パケットから名前を読む](examples/packet_fields.ceru) | `binding-else` で、名前の途中とヘッダーの途中で切れた場合に異なる理由を返す |
| v0.13.0 | [タプルの分解](examples/tuple_bindings.ceru)と [`if` 式](examples/value_selection.ceru) | 商と末尾の数字を一度に受け取る。容量が 0 のときは割り算を省く |
| v0.13.0 | [予約と後片付け](examples/scope_exit.ceru) | 2 件目の予約に失敗して `?` で戻るときも、`defer` で 1 件目を解放する |
| v0.13.0 | [名前を探す](examples/lookup_binding.ceru) | 関数に検索条件を渡し、借りた範囲の中で最後に一致した位置と値を返す |
| v0.14.0 開発版 | [荷物を選ぶ](examples/parcel_limits.ceru)・[名前を探す](examples/symbol_lookup.ceru) | 判定関数を使い回し、検索する名前とレコードを比較する |
| v0.14.0 開発版 | [字下げで書く](examples/formatting/blocks.ceru)・[点を動かす](examples/point_path.ceru)・[荷物を量る](examples/parcel_totals.ceru) | 波括弧と字下げ、関数呼出しとドット記法、ループと `map`・`fold` を比べる |
| v0.14.0 開発版 | [在庫を調べる](examples/inventory_map.ceru) | [辞書と集合](docs/design/collection-map-set.ja.md)で記録がない倉庫と増減が 0 の倉庫を見分ける |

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

生成したコードをコンパイル・リンク・実行する場合に使うツールです。Ceruneの通常のIR・MIR・VM実行には必要ありません。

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

Windows向けリンクにはMSVCツールチェーンとWindows SDK、Linux向けリンクにはCランタイムの開発ライブラリなどが必要です。`emit-obj`によるObject生成自体には外部アセンブラは不要です。

## このプロジェクトについて

Ceruneは、プログラミング言語やコンパイラの仕組みを学び、試すために個人で開発している実験的なプロジェクトです。

### 関連リポジトリ

[Organization一覧](https://github.com/Cerune-Lang) · [各プロジェクトの役割](docs/design/ecosystem.ja.md)

参加時は[行動規範](CODE_OF_CONDUCT.md)をご確認ください。セキュリティ上の問題は[セキュリティポリシー](SECURITY.md)に沿って非公開で報告してください。

## ライセンス

Cerune のソフトウェアには、次のいずれかのライセンスを選べます。

- [MIT License](LICENSE-MIT)
- [Apache License 2.0](LICENSE-APACHE)
