# Cerune CLIリファレンス

[English](cli.en.md)

Cerune v0.13.0 のコマンドを紹介します。`cerune --version` で手元の版を確認できます。

[ネイティブ実行ファイルの作成](../design/native-build.ja.md)と[配布](../design/native-release.ja.md)ができます。[保存・実行](../design/owned-routes.ja.md)できる形式は、v0.12.0 では IR 26・VM 21 まで、v0.13.0 では IR 71・VM 64 まで、v0.14.0 開発版では IR 76・VM 69 までです。[Lean 出力](../design/lean-verification.ja.md)は検証中です。

`emit-lir`はNative生成のLIRを表示します。targetを明示し、`--ssa`でSSA経由も選べます。[LIRの観測・検証](../design/lir-observation.ja.md)を参照してください。`run-lir`は保留で、独立実行はHIR・MIR・SSA・Bytecodeです。

## コード生成先を調べる

`cerune backends` は、手元のコンパイラが生成できる C・LLVM・QBE・WAT の形式、拡張子、対象、外部ツールの例を表示します。例えば QBE IL をファイルに書くところまでなら、外部の QBE は不要です。

```sh
cerune backends --json
cerune emit-qbe examples/hello.ceru --target x86_64-unknown-linux-gnu -o hello.ssa
```

JSON の `cerune-backends-v1` で、`implemented` はこのビルドへの組込み、`can_emit` は生成コマンドの利用可否を示します。実際の入力とターゲットは生成時に検査します。一覧の作成にはコンパイラに組み込んだ情報だけを使います。

`tools` には、生成したファイルの処理に使うツールの例が工程順に並びます。各ツールの役割は、通常表示ではツール名の後の括弧内、JSON では `tools[].role` で確認できます。`ci_version` は CI で使う版の例です。

| 生成先 | ツール | `role` | 処理 |
| --- | --- | --- | --- |
| C | `cc` | `compile/link` | C ソースをコンパイルし、リンクして実行ファイルを作る |
| LLVM | `clang` | `compile/link` | LLVM IR をコンパイルし、リンクして実行ファイルを作る |
| QBE | `qbe` | `lower` | QBE IL をアセンブリに変換する |
| QBE | `clang` | `assemble/link` | アセンブリからオブジェクトを作り、リンクして実行ファイルを作る |
| WAT | `wat2wasm` | `assemble` | WebAssembly のテキスト形式をバイナリ形式に変換する |
| WAT | `node` | `run` | JavaScript のホストから WebAssembly モジュールを実行する |

`link` と `run` の `unchecked` は手元の環境での確認が必要な工程を表します。WAT の例では変換したモジュールをホストが直接読み込むため、`link` は `not-applicable` です。

[組み込む生成先の選び方](../design/architecture.ja.md#コード生成先の選択)と[QBE の取得手順](../../.github/vendor/qbe/README.md)も参照してください。

## 観測結果の一括保存

`observe` は 1 回のコンパイルでソース全文、HIR、MIR、注釈付きアセンブリ、`manifest.json` を保存します。`--target` で生成先を、`-o` で新しいディレクトリを指定します。外部ツールの起動、リンク、プログラムの実行を伴わず、両方のヒープ上限を設定できます。

`--emit` を繰り返して `bytecode`、`c`、`llvm`、`qbe`、`wat`、`asm` を追加できます。たとえば `--emit bytecode --emit llvm` で、命令とソース位置の対応表を含むバイトコードと、注釈あり・なしの LLVM IR を一緒に保存できます。名前の省略、重複、一覧にない名前はエラーです。

`program.o` も必要な場合は、次のうち一つを選びます。`--ssa`、`--pass`、`--reuse-registers` の指定が反映されます。

| 指定 | 基本の記録に加わるもの |
| --- | --- |
| `--emit obj` | 通常のオブジェクトファイル |
| `--emit obj-origins` | 出所シンボル付きのオブジェクトファイル |
| `--object` | 出所シンボル付きのオブジェクトファイル、LIR、機械語一覧、出所の対応表、オブジェクト内の位置表 |

Cerune のリポジトリで試すときは、Git の対象外になっている `target/` に保存します。親の `target/` を先に用意し、`-o target/observe-demo` のように毎回新しい名前を選びます。 [保存内容と共有前の確認](../design/observation-bundle.ja.md)を参照してください。

## 呼出し深さ

通常実行・生成経路・Native buildは `--call-depth-limit N` を使います。既定128、指定範囲1〜128です。上限ちょうどの呼出しは実行し、次のソース関数へ入る直前に停止します。引数は左から先に評価します。

| 対象 | 設定の扱い |
| --- | --- |
| run / run-ir / run-mir（SSAを含む）/ run-vm | 同じ上限を入出力・プログラム引数と一緒に実行器へ渡す。runtime-v1指定時の深さ超過はcall-v1の全履歴を出力 |
| emit-c / emit-llvm / emit-qbe / emit-wat | 同じ上限の検査と値を生成物に残す。LLVM・QBEはスカラーのみでも明示targetが必須 |
| emit-lir / emit-asm / emit-obj / build native | 同じ上限付きLIRから生成。LIRに値、ASM・Objectに検査と診断用の上限値を保持。buildのmanifestにもcall_depth_limitを保存 |
| observe | 設定値を manifest に記録し、Native と追加の C・LLVM・QBE・WAT に適用。バイトコードの深さは実行時に指定 |
| release native | buildに記録された設定を変更せず保持。以前のbuildで記録がない場合は追加せず、release側の値はnull（不明）とする |
| check / fmt / emit-sources / emit-ir / emit-mir / emit-bytecode | この実行設定の指定を受け付けない。ソース・共通IR・bytecodeの表現自体には設定を埋め込まない |

**1〜128は意味上の公開設定範囲であり、物理stack・memoryの安全保証ではありません。** 大きな局所値・集約値、生成補助関数も物理資源を消費します。検出できる確保失敗はallocation-failed、OS／エンジン側のstack不足はその失敗として残し、depth-limitへ変換しません。すべての物理的不足を共通診断で捕捉する保証はありません。上限の拡張は各経路の検証結果を基に別変更で判断します。

[再帰と呼出し領域の設計](../design/recursion.ja.md)にAPI・互換性・物理資源の制約を記載しています。

## 子プロセスの接続

`run`系列は`--process-config <JSONファイル>`でWindows/Linuxの登録先・環境・作業場所・上限を明示します。指定なしは未接続です。設定異常は実行前のCLIエラー、実行中の子の失敗や非0終了は返却値です。`--`以降はプログラム引数として維持します。[契約と設定例](../design/subprocess-cli.ja.md)を参照してください。

## 同じ時刻列で実行する

`cerune run examples/time/elapsed.ceru --clock-samples-ns 0,19` で、最初の読取りに 0、次に 19 ns を返します。`run-ir`、`run-mir`（SSA を含む）、`run-vm` と [WAT ホスト](../../experiments/wat_host/README.md) でも使えます。v0.13.0 では `run-image` でも同じ時刻列を指定できます。省略時は実時計です。

生成した実行ファイルでは `program --cerune-runtime-v1 --clock-samples-ns 0,19 --` と指定します。`--` の後はプログラムの引数です。時計を使う LLVM・QBE・ASM・Object には `cerune emit-clock-runtime` で生成した C11 ファイルをリンクします。記録付きのときはこのコマンドにも `--with-trace` を付けると、記録と時計の処理を一つのファイルで取得できます。[生成から実行まで](../../experiments/timing/README.md)

0 から始まる昇順（同値可）の `u64` を十進数で 1〜10,000 個指定します。値が尽きた後の読取りは、その呼出し位置で `clock-samples-exhausted` として停止します。[実測例](../../experiments/timing/README.md)

## コマンド

`cerune --help` でインストール済みの版の書式を確認できます。以下の `<…>` は置き換える値、`[…]` は省略できる指定です。

### 導入と確認

Windows x64 のインストーラーと各 OS の手順は[はじめての Cerune](../getting-started.ja.md)をご覧ください。

Linux と macOS では、CLI と GUI を含む[キット](../distribution/compiler/README.md)を展開し、同梱の `cerune` を使って現在のユーザー用にインストールできます。

```text
cerune install --user [--path]
cerune uninstall --user
```

`./cerune-kit/cerune install --user --path` は `$HOME/.local/share/cerune` にキットを配置し、Bash または Zsh の起動ファイルに `PATH` の設定を追加します。新しいターミナルで `cerune` と `cerune-gui` を使えます。`--path` を省くときは `$HOME/.local/share/cerune/bin/cerune` を実行します。`uninstall --user` はこの方法で導入したキットと追加した `PATH` の設定を削除します。

すべての OS で、次の書式を使って新しいディレクトリにキットを配置できます。配置した `cerune` で `doctor` を実行すると、同梱の `cerune-kit.json` に記録したファイルの SHA-256 を照合し、インストールした部品を表示します。

```text
cerune install <new-directory> [--without-gui] [--without-process-runtime]
cerune doctor
```

### ファイルを調べて実行する

```text
cerune lsp
cerune repl
cerune repl syntax show
cerune repl syntax set [--let optional|required|forbidden] [--infer optional|required|forbidden] [--blocks either|braces|indent] [--conditions either|parenthesized|bare] [--function-bodies either|block|expression]
cerune repl syntax reset
cerune debug-trace <trace.jsonl> [--event <number> | --dap]
cerune check <file>
cerune fmt <file> [--let preserve|show|hide] [--infer preserve|show|hide] [--blocks preserve|braces|indent] [--conditions preserve|parenthesized|bare] [--function-bodies preserve|block|expression] [--check | --write | -o <file>]
cerune run <file> [--trace <new-file> [--trace-db] [--trace-tcp]] [--db-config <json>] [--tcp-config <json>] [--ffi-config <json>] [--trace-event-limit <count>] [--trace-byte-limit <bytes>] [--file-root <directory>] [--process-config <json>] [--diagnostic-format runtime-v1] [-- <arguments...>]
cerune run-ir <file> [--trace <new-file> [--trace-db] [--trace-tcp]] [--db-config <json>] [--tcp-config <json>] [--ffi-config <json>] [--trace-event-limit <count>] [--trace-byte-limit <bytes>] [--file-root <directory>] [--process-config <json>] [--diagnostic-format runtime-v1] [-- <arguments...>]
cerune run-mir <file> [--ssa [--pass <name>]] [--db-config <json>] [--tcp-config <json>] [--ffi-config <json>] [--trace <new-file> [--trace-db] [--trace-tcp]] [--trace-event-limit <count>] [--trace-byte-limit <bytes>] [--file-root <directory>] [--process-config <json>] [--diagnostic-format runtime-v1] [-- <arguments...>]
cerune run-vm <file> [--db-config <json>] [--tcp-config <json>] [--ffi-config <json>] [--trace <new-file> [--trace-db] [--trace-tcp]] [--trace-event-limit <count>] [--trace-byte-limit <bytes>] [--file-root <directory>] [--process-config <json>] [--diagnostic-format runtime-v1] [-- <arguments...>]
cerune --version
cerune digest (--stdin | --compiler)
```

最初の `--` に続く値はプログラムの引数です。ファイル操作には `--file-root`、[SQLite](../design/sqlite.ja.md) には `--db-config`、[TCP](../design/tcp-client.ja.md) には `--tcp-config` を指定します。SQLite の実行には `sqlite` 機能を有効にした Cerune が必要です。

[TLS 接続と HTTPS GET](../design/secure-clients.ja.md) には `tls` 機能を有効にした実行環境を使い、`--tcp-config` で v3 設定を指定します。

`--ffi-config` は実行者が確認した C ライブラリと関数の型を登録します。`extern "C"` と `std:ffi` の[呼出し例とトレース](../design/c-ffi.ja.md)を参照してください。

### プロジェクトを作って実行する

[カウンタの実行例](../design/project-core.ja.md)で、起動するアプリの名前、ソースの読取り範囲、保存した許可の使い方を確認できます。

[登録済みのアプリ](../design/project-core.ja.md#既存のアプリを登録する)を `project run` で起動するときは、最初に `<名前> --manifest <設定ファイル> --allow-read <ディレクトリ>` を指定します。続けて経路と SHA-256、次に `--file-root` や `--process-config` など実行時の接続を指定します。`--` より後はアプリに渡す引数です。

`--route` に `hir`（既定）、`mir`、`ssa`、`vm`、または `ssa-sccp-v1` などの変換名を指定します。[同じ時刻列を使うテスト](../design/project-core.ja.md#最適化の前後で同じ時刻を読む) では、最適化の前後で出力と停止位置を照合します。

```text
cerune project plan <name> --manifest <path> [--route <route>] [--json]
cerune project grant create <name> --manifest <path> --target <app> --route <route> --allow-read <directory> --file-root <directory> --permissions-sha256 <digest> --valid-for <seconds>
cerune project grant <show|revoke> <name>
cerune project run <name> --manifest <path> --allow-read <project-directory> [--route <route>] [--source-sha256 <digest>] [--dependency-lock-sha256 <digest>] [--permissions-sha256 <digest> | --saved-grant <name>] [run options] [-- <arguments...>]
cerune project init <new-directory>
cerune project lsp <name> --manifest <path> --allow-read <project-directory>
cerune project graph <name> --manifest <path> --allow-read <project-directory> [--json]
cerune project list --manifest <path> [--json]
cerune project fmt <relative-source> --manifest <path> --allow-read <project-directory> [--check | --write]
cerune project check --manifest <path> --allow-read <project-directory> [--sources] [--json]
```

[登録アプリから C 関数を呼ぶ](../../examples/ffi/README.md)ときは `ffi-targets` に名前を列挙し、`project run` に `--permissions-sha256` と `--ffi-config` を渡します。

### ライブラリを梱包・取得する

```text
cerune project fetch (--allow-git <https-url> | --mirror <repository> --url <https-url>) [--subdir <directory>] --rev <commit> --git <git-path> -o <new-tar>
cerune project fetch --allow-registry <https-catalog-url> --package <name> --require <range> --curl <curl-path> [--ca-file <pem>] -o <new-package>
cerune project catalog --allow-read <package-directory> -o <new-catalog> <relative-package-file>...
cerune project pack --manifest <path> --allow-read <project-directory> -o <new-file>
cerune project lock --manifest <path> --allow-read <project-directory> -o <new-file>
cerune project lock --manifest <path> --allow-read <project-directory> (--check | --diff) [--json]
```

### テスト、ビルド、配布を行う

`project test` は登録したテストを実行します。v0.12.0 から使える `--case <名前>` と `--route <経路>` に加え、v0.13.0 では `--target <登録名>` で実行対象を絞り込めます。

`project test preview` で実行前に対象を確認できます。実行時に `--plan-sha256` を付けると、全件の登録内容を照合します。`-` で始まる名前は `--case=-edge` や `--target=-demo` と書きます。[配置と登録](../design/project-core.ja.md#既存のプロジェクトにテストを置く)と[実行例](../design/project-core.ja.md#実行前に対象を確認する)を参照してください。

`Cerune.test.toml` の `[tests.<ケース名>.expect]` では、期待する出力を `stdout`、`stdout_lines`、`stdout_file` のいずれか 1 つで指定します。[複数行の標準出力を指定する](../design/project-core.ja.md#複数行の標準出力を指定する)で、各行末の LF や末尾の改行を設定する方法を説明しています。`project test plan --json` の `expect.stdout` には、指定したファイルの内容も含めて期待する出力の全文が載ります。

`project build native` の `[native build options]` には `build native` と同じライブラリ指定が使えます。子プロセス、SQLite、TCP を使うプログラムには、それぞれの操作を実装する静的ライブラリを指定します。

```text
cerune project test --manifest <path> --tests <path> --allow-read <project-directory> [--target <name> | --target=<name>] [--case <name> | --case=<name>] [--route <route>] [--plan-sha256 <digest>] [--json]
cerune project test preview --manifest <path> --tests <path> [--target <name> | --target=<name>] [--case <name> | --case=<name>] [--route <route>] [--json]
cerune project matrix <plan|run> --manifest <path> --tests <path> --matrix <path> [--allow-read <project-directory> [--plan-sha256 <digest>]] [--json]
cerune project test <list|plan> --manifest <path> --tests <path> [--json]
cerune project release plan --manifest <path> --tests <path> --release <path> --target <triple> [--json]
cerune project release verify --manifest <path> --tests <path> --release <path> --target <triple> --allow-read <project-directory> --build <directory> --receipt <new-file> [--json]
cerune project release package --receipt <candidate.json> --build <directory> --archive <new-file.tar.gz> [--json]
cerune project build (ir|vm) <name> --manifest <path> [--source-sha256 <digest>] [--dependency-lock-sha256 <digest>] --allow-read <project-directory> --include-sources -o <new-file> [--call-depth-limit <1..128>] [--string-heap-limit <bytes>] [--array-heap-limit <bytes>]
cerune project build native <name> --manifest <path> [--profile <name>] [--source-sha256 <digest>] [--dependency-lock-sha256 <digest>] (--plan | --allow-read <project-directory>) --target <triple> --linker <clang-path> -o <new-directory> [native build options]
cerune build (ir|vm) <file> --include-sources -o <new-file> [--call-depth-limit <1..128>] [--string-heap-limit <bytes>] [--array-heap-limit <bytes>]
cerune build (ir|vm) --source-stdin --include-sources --stdout [--call-depth-limit <1..128>] [--string-heap-limit <bytes>] [--array-heap-limit <bytes>]
cerune inspect-image (ir|vm) (<file>|--image-stdin) [--json]
cerune release (ir|vm) <image-file> --include-sources -o <new-directory> [--manifest <path> --target <app>]
cerune inspect-release (ir|vm) <directory> [--manifest <path> --target <app>] [--release-sha256 <digest>] [--json]
cerune run-image (ir|vm) (<file> [--allow-stdin] [--manifest <path> --target <app> --permissions-sha256 <digest> [--file-root <directory>] [--process-config <json>]]|--image-stdin) [--clock-samples-ns <0,...>] [--trace <new-file>] [--diagnostic-format runtime-v1] [--argument-count-limit <count>] [--argument-byte-limit <bytes>] [-- <arguments...>]
cerune build native <file> --target <triple> --linker <clang-path> -o <new-directory> [--process-runtime <archive>] [--db-runtime <archive>] [--tcp-runtime <archive>] [--ssa] [--include-sources]
cerune release native <build-directory> -o <new-directory>
```

### 変換の途中を調べてコードを生成する

```text
cerune emit-sources <file> [-o <sources.json>]
cerune emit-ir <file> [-o <output.ceir>]
cerune emit-c <file> [--with-trace] [--target <triple>] [-o <output.c>]
cerune emit-clock-runtime [--with-trace] [-o <runtime.c>]
cerune emit-trace-runtime [-o <runtime.c>]
cerune emit-llvm <file> [--with-trace] --target <triple> [--annotate-origins] [-o <output.ll>]
cerune emit-wat <file> [--with-trace] [-o <output.wat>]
cerune emit-wat-library <file> --export <name> [--export <name> ...] [--include-sources] -o <new-directory>
cerune emit-qbe <file> [--with-trace] --target <triple> [-o <output.ssa>]
cerune emit-lir <file> [--ssa] --target <triple> [-o <output.lir.txt>]
cerune emit-asm <file> [--with-trace] [--ssa] [--reuse-registers] [--target <triple>] [--annotate-origins] [-o <output.s>]
cerune emit-obj <file> [--with-trace] [--ssa] [--reuse-registers] --target <triple> [--annotate-origins] -o <output.o>
cerune observe <file> [--ssa [--pass <name>]] [--emit <name>]... [--reuse-registers] [--lir] [--object] --target <triple> -o <new-directory>
cerune emit-mir <file> [--ssa [--pass <name>]] [-o <output.txt>]
cerune emit-bytecode <file> [-o <output.cebc>]
```

### 配列の各要素を計算する

SSA の変換は `--ssa --pass <名前>` で 1 つ選べます。省略すると元の SSA を使います。

- `ssa-const-fold-v1`　[同一ブロックの定数畳み込み](../design/ssa-constant-folding.ja.md)
- `ssa-copy-elim-v1`　[整数と真偽値のコピー除去](../design/ssa-copy-elimination.ja.md)
- `ssa-sccp-v1`　[合流点を通る定数伝播と分岐の簡約](../design/ssa-sccp.ja.md)
- `ssa-licm-v1` [ループの前に移せる計算](../design/ssa-licm.ja.md)。ループを扱う `run-mir` や Native で使います。

`emit-asm`・`emit-obj`・`observe` は [レジスタの再利用](../design/native-encoder.ja.md) を `--reuse-registers` で選べます。

次の 2 つは SSA の関数を名前で選びます。[入力の並べ方と SIMD・GPU の照合手順](../design/compute.ja.md)

```text
cerune emit-wgsl <file> --function <name> [-o <shader.wgsl>] [--ssa --pass <name>]
cerune compute <file> --function <name> --input <columns.json> [--backend cpu|gpu|compare|simd|compare-simd] [--workers <1..64>] [--gpu-api vulkan|dx12|metal --gpu-device hardware|software] [--atol <n>] [--rtol <n>] [--ssa --pass <name>] [--observe <new-directory>]
```

## 保存した計算を実行する

`inspect-image` は保存ファイルを検査し、プログラムを起動する前に[同梱ソースと操作一覧](../design/owned-routes.ja.md#保存した命令とソースを実行前に調べる)を表示します。通常はタブ区切りで、`--json` を付けると `cerune-image-inspection-v1` の JSON が得られます。`--image-stdin` はパイプやファイルから保存データを受け取ります。形式や参照先が不正な場合は、標準エラーに理由を出し、終了コード 1 を返します。

`release ir` と `release vm` は、ソースを含む保存ファイルと検査用の目録を新しいディレクトリに書きます。`inspect-release` で照合できます。コマンドの使用例は[配布と受取時の検査](../design/owned-routes.ja.md#保存したプログラムを配布する)をご覧ください。

[1 から 10 まで足す例](../../experiments/images/triangular.ceru) を `cerune build vm experiments/images/triangular.ceru --include-sources -o sum.vm.json` で保存します。`cerune run-image vm sum.vm.json` で 0 と 55 が順に表示されます。IR で試すには両方の `vm` を `ir` に替えます。**ファイルには元のソース全文が含まれます。** 対象は整数・浮動小数点数・真偽値・文字列連結・固定長配列・動的配列（最大8次元）・[`type` で宣言した値のコピーと更新](../../examples/packet_counter.ceru)・[フィールドの既定値](../../examples/product_update_order.ceru)・[`enum` と条件付き `match`](../../examples/match_guards.ceru)を使う[小さな計算](../design/owned-routes.ja.md)です。

単一ファイルや標準入力から [同梱の `std:option` を使う例](../../experiments/images/optional_byte.ceru)も保存できます。読込み時に同梱モジュールの名前、版、本文を照合します。相対パスで他のファイルを読むときは [登録アプリの例](../design/owned-routes.ja.md#保存したアプリの停止位置をたどる) を参照してください。利用者が渡すファイルまたは標準入力の上限は 32 KiB です。ファイルと標準入力からの `build` は、先頭から最大32,769バイトを読み、上限内のときにUTF-8を検査します。[保存形式と上限](../design/owned-routes.ja.md#標準モジュールを含めて32-kibを超える場合)を確認してください。

POSIX シェルでは [配列を表示する例](../../experiments/images/display.ceru) を次のように実行できます。上限は UTF-8 のバイト数で数えます。保存データにはソース全文が含まれるため、`--stdout` の出力先にはパイプかファイルを指定します。検証ツールでは最初のコマンドの終了コードと標準エラーを確認し、成功したときだけ[保存形式ごとの上限](../design/owned-routes.ja.md#同じ表示を65回書くとどの形式になるか)に収まるデータ（最大 8 MiB）を次のプロセスへ渡します。実行するプログラムの標準入力は未接続です。

```sh
cerune build vm --source-stdin --include-sources --stdout < experiments/images/display.ceru |
  cerune run-image vm --image-stdin
```

`cerune run-image ir seed.ir.json -- 1337 3` は、[保存した数列の例](../design/owned-routes.ja.md#保存したプログラムに引数を渡す)に2個の引数を渡します。個数と合計バイト数の上限は `--` の前に `--argument-count-limit` と `--argument-byte-limit` で指定できます。

保存したプログラムで行を読むときは、JSON をファイルで渡し、`cerune run-image vm lines.vm.json --allow-stdin` と指定します。[2行を読み取る例](../design/owned-routes.ja.md#保存したプログラムに行を渡す)で、入力を許可した場合と省略した場合を試せます。

[`flush();` を含むプログラム](../design/owned-routes.ja.md#次の入力を待つ前に返信する)も保存できます。次の行を読む前に相手へ返信を送るときに使います。

`project build` で[複数のファイル](../design/owned-routes.ja.md#複数ファイルのアプリを保存する)を保存するときは、入口、依存先、標準モジュールを合わせて最大 64 件です。入口だけなら 32 KiB、入口と依存先が計 2 件以上なら 1 件 64 KiB、合計 192 KiB までです。

標準モジュールは 1 件 32 KiB、合計 64 KiB までです。読込み時に名前、版、本文を照合します。ファイル操作や子プロセスの実行には起動時に指定した許可を使います。

外部の C 関数を呼ぶ[距離の計算例](../../examples/ffi/hypot.ceru)は、[FFI の設定](../design/c-ffi.ja.md)を用意してソースから実行します。IR・VM の保存時に `images do not support extern "C" declarations` と表示された場合は、取り込んだモジュールも含めて `extern "C"` の宣言を確認してください。

`build vm` と `project build vm` は、保存する関数ごとに、引数・局所変数・一時値の保存場所（スロット）と VM 命令を数えます。どちらかが上限を超えると、関数名（トップレベルなら `entry`）、実際の個数、保存形式ごとの上限を表示します。例えば `function "summarize" has 257 slots (limit 256)` と出たら、`summarize` の処理の一部を小さな関数に移してください。

表を上から順に読み、最初に当てはまる行を選びます。v0.13.0 では `attempt` の行から、v0.14.0 開発版では表の先頭から確認します。`const fn` で[送信長の整数配列](../../examples/packet_sizes.ceru)を作る例は IR 65・VM 58、[パケット名の文字列配列](../../experiments/images/packet_labels.ceru)を作る例は IR 67・VM 60 です。[気温の記録例](../../experiments/images/packet_record.ceru)では、パケット名と気温の配列をレコードにまとめるため、IR 68・VM 61 を使います。

| プログラムで使うもの | IR | VM |
| --- | --- | --- |
| [`invoke` で呼ぶ関数の型に候補が一つだけあり、その関数が取り込む値は 0 個](../design/owned-routes.ja.md#呼び出し先が一つのとき)（開発版） | 76 | 69 |
| [借用引数のある関数値、または `T: Record` を指定して具体化した関数や型](../design/owned-routes.ja.md#借用引数のある関数値の保存)（開発版） | 75 | 68 |
| [`fn id::<u8>` のように型や長さを指定して関数を値にする](../design/owned-routes.ja.md#型引数を指定した関数値を保存する)（開発版） | 74 | 67 |
| [名前付き積型を借りる](../design/owned-routes.ja.md#名前付き積型を借りる)（開発版） | 73 | 66 |
| [固定長配列のフィールドを借りる](../design/owned-routes.ja.md#固定長配列のフィールドを借りる)（開発版） | 72 | 65 |
| [`attempt` で計算結果や配列の要素を受け取る](../design/owned-routes.ja.md#ゼロ除算を受け取って処理を続ける) | 71 | 64 |
| `invoke` で関数値を呼び出す（[しきい値を取り込む例](../../examples/thresholds.ceru)・[候補が二つの例](../../examples/visit_lines.ceru)） | 70 | 63 |
| [`const fn` が列挙値を扱う場合（レコードや配列に含む場合も該当）](../design/owned-routes.ja.md#届いたバイト数から残りを求める) | 69 | 62 |
| [`type` で宣言したレコードを `const fn` の引数、戻り値または関数内の式に使う](../design/owned-routes.ja.md#気温を記録したパケットを読み戻す) | 68 | 61 |
| [`const fn` の引数、戻り値または関数内の式で文字列やその固定長配列を使う](../design/owned-routes.ja.md#パケット名の配列を読み戻す) | 67 | 60 |
| [定数の初期式で `match` が選んだ整数を `const fn` に渡す](../design/owned-routes.ja.md#選んだ整数を定数関数に渡す) | 66 | 59 |
| [`const fn` の宣言](../design/owned-routes.ja.md#関数で計算した表を読み戻す) | 65 | 58 |
| [定数の初期式で使う `if` 式、または配列・タプル・レコード・列挙値の比較（`==`、`!=`）](../design/owned-routes.ja.md#定数の比較と分岐を読み戻す) | 64 | 57 |
| [`(1, true)` などのタプル](../design/owned-routes.ja.md#タプルを保存して実行する) | 63 | 56 |
| [実行時に値を選ぶ `if` 式](../../examples/value_selection.ceru) | 62 | 55 |
| [`std:process::session` で子プロセスの最初の1行を受け取る](../design/owned-routes.ja.md#保存したアプリで子プロセスの起動を確認する) | 59 | 52 |
| [保存したアプリでの時刻の読取り](../design/owned-routes.ja.md#保存したアプリに同じ時刻列を渡す) | 57 | 50 |
| [文字列・真偽値・浮動小数点数・レコード・列挙値を使う定数式](../design/owned-routes.ja.md#設定値をコピーした後に元の値を確かめる) | 56 | 49 |
| 列挙値の `match` で決めた `i64` 定数（[対応する式と検査方法](../design/owned-routes.ja.md#配列の長さを決めた定数を調べる)） | 54 | 48 |
| 浮動小数点数を含む型変換（`std:num::float` を含む） | 53 | 47 |
| 1次元の整数配列定数、または各次元のどれかが65〜128要素の固定長配列 | 52 | 46 |
| 合計32 KiBを超える標準モジュール | 51 | 45 |
| [パケットから名前を読む例](../design/owned-routes.ja.md#必要な区間だけを文字列にする)のように、IR 35 の JSON だけが 1 MiB を超え、2 MiB 以内に収まる場合 | 55 | 30（上限 1 MiB） |

`invoke` の呼び出し先は関数の型ごとに 1〜16 個保存できます。プログラム全体で同じ型の関数値を集め、関数の定義ごとに 1 候補と数えます。引数の型、順序、渡し方（値渡し・借用）と戻り値の型で関数の型が決まります。引数は 0 個でも、異なる型の組み合わせでもかまいません。戻り値の型には `void` も使えます。開発版では、表の先頭の条件を満たす `invoke` が一つでもあれば、ファイル全体に IR 76・VM 69 を使います。

[名前順に並べる例](../../examples/symbol_order.ceru)では、`sort::stable_indices_by` に渡す比較関数の型は `fn(Symbol, Symbol) -> bool` です。比較に使う `fn by_name` が唯一の候補で、取り込む値は 0 個です。`inspect-image` の `format_version` を見ると、v0.13.0 では IR 70・VM 63、v0.14.0 開発版では IR 76・VM 69 です。どちらの `run-image` でも、同じ名前 `"add"` の行番号が 7、12 の順に表示されます。

```sh
cerune build ir examples/symbol_order.ceru --include-sources -o symbol_order.ir.json
cerune inspect-image ir symbol_order.ir.json
cerune run-image ir symbol_order.ir.json
cerune build vm examples/symbol_order.ceru --include-sources -o symbol_order.vm.json
cerune inspect-image vm symbol_order.vm.json
cerune run-image vm symbol_order.vm.json
```

無名関数に数値・真偽値・文字列を取り込むには、`[]` に変数名と型を明記します。同じ関数の定義は、取り込む値が違っても 1 候補と数えます。上のコマンドの `symbol_order` をすべて `thresholds` または `visit_lines` に替えると、次の 2 例を試せます。v0.13.0 と v0.14.0 開発版は、いずれの例も IR 70・VM 63 で保存します。

- [測定値の例](../../examples/thresholds.ceru)では、`above(18)` と `above(22)` が同じ無名関数に異なるしきい値を取り込みます。各しきい値を超えた件数が `4`、`2` の順に表示されます。
- [行を表示する例](../../examples/visit_lines.ceru)では、`fn(i64, string) -> void` の候補が 2 つあります。`plain` は各行の本文を表示します。`numbered` は取り込んだファイル名と行番号を添え、空行も `("ops.txt", 2, "")` と表示します。

v0.14.0 開発版で `symbol_order` をすべて `symbol_keys_by_type` に替えると、[宣言を検索する例](../../examples/symbol_keys_by_type.ceru)を試せます。`lookup` は `Import`、`Header`、`Constant` の各型に応じて `fn import_key`、`fn key::<Header>`、`fn key::<Constant>` を受け取り、`invoke(key_of, row)` で呼びます。各型の候補は一つずつで、取り込む値は 0 個です。`format_version` は IR 76・VM 69 になります。

`borrowed_operations` に替えると、[配送伝票の例](../../examples/borrowed_operations.ceru)を IR 75・VM 68 で保存できます。各便の荷物一覧を借りる関数は、個数を数える関数と総重量を求める関数の二つです。例えば `fn(borrow Batch<i64>) -> i64` の候補は `fn count::<i64>` と `fn sum_weights` です。

v0.13.0 では、`std:runtime` の `attempt` で整数の二項演算、単項の負号（`-n`）、真偽値の式を評価するプログラムを IR 71・VM 64 で保存できます。[保存と実行の例](../design/owned-routes.ja.md#ゼロ除算を受け取って処理を続ける)では、関数呼出し、条件分岐、ループも使います。

上のコマンドの `symbol_order` をすべて `runtime_capture` に替えて、[除算の例](../../examples/runtime_capture.ceru)を実行してみましょう。どちらの形式でも `4`、`division-by-zero`、`continued` を 1 行ずつ表示します。`cerune inspect-image vm runtime_capture.vm.json` で確認すると、`format_version` は `64` です。

[整数変換の例](../../examples/runtime_conversion.ceru)では `convert<u8>(value)` が `0` と `255` を受け取り、`-1` と `256` で範囲外を返します。`attempt` 内で[配列の要素を読む処理](../../examples/runtime_index.ceru)や[浮動小数点数から整数への変換](../design/owned-routes.ja.md#浮動小数点数から整数へ変換する)も保存できます。

v0.14.0 開発版では、IR 71・VM 64 で `attempt` の公式例 9 本をすべて保存して実行できます。v0.13.0 でも保存できる 6 本に、[`f32` への変換](../design/owned-routes.ja.md#精度を保てる数だけを変換する)、[範囲を借りて読む例](../design/owned-routes.ja.md#借りた範囲の長さを調べてから読む)、[行と列を指定して書き込む例](../design/owned-routes.ja.md#行と列を確認してから書き込む)が加わりました。この 3 本では `build` と `run-image` の両方に開発版を使ってください。

`cerune build vm examples/packet_sizes.ceru --include-sources -o packet.vm.json` で送信長の例を保存します。`cerune inspect-image vm packet.vm.json` を実行すると、`format_version` の行に `58` と表示されます。

`constant_evaluation` の行には、定数の ID、初期値の計算に使った命令数の順にタブで区切って表示します。たとえば ID が `2` なら、同じソースに `cerune emit-ir examples/packet_sizes.ceru` を使い、`const %TABLE@2` の下の `evaluation steps=` と照合できます。`--json` では `constant_evaluations` 配列の `id` と `evaluation_steps` が対応します。IR と VM のどちらも、命令数を記録した定数だけを宣言順に並べます。該当する定数が 0 件のときは、この行と JSON 項目を省きます。

IR と VM はそれぞれの JSON のバイト数で保存形式を選びます。IR 43 で 2 MiB を超えると IR 58、VM 37 で 2 MiB を超えると VM 51 を使います。[Symnexa の例](../design/owned-routes.ja.md#ir-43-または-vm-37-で-2-mib-を超える場合)では IR だけが 2 MiB を超えるため、IR 58・VM 37 になります。

IR 46・VM 40 で保存を試みたとき、関数の総数や番号が上限を超えた経路では IR 50・VM 44 を使います。関数の総数と番号が収まり、JSON が 2 MiB を超えた経路では IR 49・VM 43 を使います。関数が4,097個以上、NodeId が131,072以上、または BindingId が32,768以上の場合は IR 60 を使います。VM 53 は関数の数か命令・定数の NodeId がこの範囲に入ったときに使います。

短いソースでも、補助関数が増えると IR 60・VM 53 を使うことがあります。例えば IR 43・VM 37 に収まる操作でも、関数が2,049個になると切り替わります。[関数の数と番号の上限](../design/owned-routes.ja.md#関数や番号が増えた場合)を参照してください。

IR 47〜54・56〜76 と VM 41〜69 の JSON は最大 8 MiB です。上限を超えた経路だけ、IR 60 なら IR 61、VM 53 なら VM 54 で保存を試みます。どちらも[項目名を一度だけ書いて容量を節約します](../design/owned-routes.ja.md#ir-60-または-vm-53-で-8-mib-を超える場合)。それでも上限を超えると、`image too large` と表示してビルドを止めます。再実行にはその形式を読み込める版を使います。

ファイル単体が大きすぎる場合、`source too large` の後に、最初に上限を超えたファイルの番号、名前、実際のバイト数と上限が表示されます。合計が大きすぎる場合は、対象の種類と合計も表示されます。例えば `bundled modules total 65537 bytes (limit 65536)` は、標準モジュールの合計が上限を 1 バイト超えたことを示します。

[保存したアプリにファイル操作を許可する](../design/owned-routes.ja.md#保存したアプリにファイル操作を許可する)ときは、信頼できる JSON ファイルを選びます。`--manifest` と `--target` でアプリを指定し、`--permissions-sha256` に `project plan` で確認した許可一覧の SHA-256、`--file-root` に操作先を渡します。4項目をすべて省くと最初のファイル操作で `unconfigured` になります。

[子プロセスを実行する](../design/owned-routes.ja.md#保存したアプリで子プロセスを実行する)には、`--manifest`、`--target`、`--permissions-sha256` に `--process-config <json>` を追加します。`--file-root` と併用できます。ファイルと子プロセスのうち使う方を指定してください。

IR 48・51〜54・56〜57・59〜76 と VM 42・45〜50・52〜69 では[非同期の子プロセス](../design/owned-routes.ja.md#git-の読取り中に画面を操作する)にも同じ指定が使えます。`--trace` には受付番号と状態遷移が残り、`session.wait_line` の `received` で通知のバイト数を確認できます。

## 対話入力で一つずつ実行する

v0.14.0 開発版で初めて `cerune repl` を起動すると、文法で使える表記を自由に組み合わせられる Freeform になります。シェルで `cerune repl syntax show` を実行すると、[現在の設定](#対話入力の表記を設定する)を確認できます。

Freeform で `cerune repl` を起動し、次の行を順に入力します。`:run` の後に `7` が表示されます。

```text
mut x: = 0;
if x == 0:
    if false {
        x = 42;
    }

    // ここで x はまだ 0 です。
    else {
        x = 7;
    }
print(x);
:run
:quit
```

Enter を押すたびに改行が入り、`}` の後も、空行やコメントの後も入力を続けられます。上の例で `else` は内側の `if false` に続きます。[字下げを変えて外側の条件に続ける例](../design/syntax-profile.ja.md#対話入力で-else-を続ける)も試せます。

| 入力 | 動作 |
| --- | --- |
| `:run` だけの行 | 入力済みのプログラムを 1 回実行し、次のプログラムの入力を始める |
| `:reset` だけの行 | 入力中のプログラムだけを消す。表記の設定はそのまま使う |
| `:quit` だけの行 | 入力中のプログラムを破棄して終了する |
| 入力の終わり（EOF） | 残ったプログラムを 1 回実行して終了する |

端末には先頭で `cerune>`、続きで `...` が表示されます。プログラムごとに変数と関数を定義し、`print` で結果を表示します。診断の行番号は入力の先頭から数えます。ブロックコメントの中に書いた `:run` などはコメントの一部です。

1 回の入力は改行を含む UTF-8 で最大 1 MiB です。`import` で読めるのは同梱の標準モジュールです。実行中のプログラムから読む標準入力は最初から EOF で、コマンド引数は 0 件です。ファイル、子プロセス、DB、TCP、FFI の接続は未設定です。

パイプやファイルから入力すると、案内を省き、プログラムの出力を標準出力、診断を標準エラーに書きます。`:run` で確定したプログラムにエラーがあっても、次の入力を処理します。パイプやファイルから入力した場合は、すべて成功すると終了コード 0、途中でエラーがあれば 1 です。

### 対話入力の表記を設定する

シェルで `cerune repl syntax show` を実行すると、[構文プロファイル](../design/syntax-profile.ja.md)の 5 項目が表示されます。初回の出力は次のとおりです。

```toml
[syntax]
let = "optional"
infer = "optional"
blocks = "either"
conditions = "either"
function_bodies = "either"
```

プロジェクトでも同じ表記を使うときは、表示された 5 項目を `Cerune.toml` の `[syntax]` に転記できます。`cerune repl syntax set` は 1〜5 項目を受け取り、指定した項目だけを REPL 用に保存します。次の例を試す前に `show` の出力を控えておくと、後で `set` に元の値を指定できます。

```sh
cerune repl syntax set --let required --infer forbidden --blocks indent --conditions bare --function-bodies expression
cerune repl
```

この設定では、関数の戻り値を `=>` の後に書き、宣言に `let` を付けて `infer` を省きます。条件全体を囲む丸括弧を省き、`if` の本体を字下げします。次の例は、この設定でも Freeform でも `7` を表示します。

```text
fn next(n: i64) -> i64 => n + 1;
let value: = next(6);
if value > 0:
    print(value);
:run
:quit
```

シェルに戻って `cerune repl syntax set --blocks either` を実行すると、他の 4 項目を保ったまま、波括弧と字下げの両方を使えるようになります。`let` と `infer` の既定値は `optional`、残りの 3 項目は `either` です。`--function-bodies` は `show` の出力では `function_bodies` と表示されます。

`set` は次の場所に設定ファイルを自動で作ります。`cerune repl` は起動時に一度だけ設定を読み、`:run` または入力の終わりにプログラムの表記を検査します。

| OS | 保存先 |
| --- | --- |
| Windows | `%LOCALAPPDATA%\cerune\repl-syntax.toml` |
| macOS、Linux | `XDG_CONFIG_HOME` が絶対パスなら `$XDG_CONFIG_HOME/cerune/repl-syntax.toml`。それ以外は `$HOME/.config/cerune/repl-syntax.toml` |

5 項目すべてを Freeform に戻すときは、シェルで `cerune repl syntax reset` を実行します。設定ファイルの内容に誤りがあるときや、ファイルが 4,096 バイトを超えるときは、入力を実行する前にエラーが出ます。必要な設定を控えてから `reset` で設定ファイルを削除し、`set` で設定し直せます。

## 標準入力からソースを実行する

```sh
cerune digest --compiler
cerune digest --stdin < example.ceru
cerune run-vm --source-stdin --diagnostic-format runtime-v1 < example.ceru
```

上から順に、起動したコンパイラのファイル、標準入力の全バイトの SHA-256 を表示し、最後にソースを実行します。上の例は POSIX シェル用です。Windows でもバイトをそのまま渡すパイプまたはファイルを使います。同じ内容を確かめるには、検査用に読み込んだバイト列を保持し、そのコピーを各回に渡してください。

`run`・`run-ir`・`run-mir`（`--ssa` を含む）・`run-vm` で入力ファイル名を `--source-stdin` に置き換えます。コンパイラは EOF まで最大 1 MiB の UTF-8 を受け取り、メモリ上で解決します。import 先は同梱の標準モジュールに限り、実行中の行入力は最初から EOF です。ファイル・子プロセス・DB・TCP・FFI の接続指定は起動時に拒否します。実行者が指定した観測ファイルや診断は扱うソースに応じて保管してください。

## Native release

`release native <build-directory> -o <new-directory>`は成功済みbuildの実行ファイルと全規定記録を保持し、直接のruntime要求・SHA-256・日英の実行案内を追加します。外部ツールやプログラムは起動しません。target・SSA・上限・本文同梱はbuildの選択を継承し、releaseで変更できません。既存先・入力配下への出力は拒否します。

[配布契約・上限・失敗](../design/native-release.ja.md) · [実行例](../../examples/build_native/README.md)。初版はディレクトリ形式・対象システムruntime要求で、archive・installer・依存物同梱・対象環境の動作保証は含みません。

## Native build

`build native`は自前Objectを明示したClang driverでリンクします。出力ディレクトリには`program`（Linux）または`program.exe`（Windows）、非最適化HIR/MIR、選択したLIR・命令・Object、出自とリンク記録を保存します。結果は実行しません。

経路・`--target`・`--linker`・`-o`は必須です。driverの実ファイルのパスを指定し、PATH探索・暗黙のhost targetは使いません。既存出力を拒否し、親ディレクトリは事前に用意します。`--ssa`でも基準MIRを保持し、`--include-sources`で本文を追加できます。`--link-timeout-seconds`は各tool段階の上限1〜3600秒（既定60秒）です。既存のheap・argument上限4オプションに対応し、`--`以降のプログラム引数は受け付けません。

リンク失敗時はfailed状態と記録を残します。生成失敗時は出力先を作りません。build成功はホスト上の実行可否や別OS/runtime版への可搬性を保証しません。[契約](../design/native-build.ja.md) · [実行例](../../examples/build_native/README.md)。

## ソース整形

単独の `cerune fmt <file>` はファイルの構文を読み、整形結果を標準出力に表示します。字下げは空白4個、改行は LF です。コメント、文字列、数値の表記、import 順を保ちます。型や依存先の検査は `project check` で行えます。

| 選択 | 動作 |
| --- | --- |
| `--let preserve` / `show` / `hide` | 宣言の接頭辞をそのまま残す／付ける／省く |
| `--infer preserve` / `show` / `hide` | 型推論のキーワードをそのまま残す／付ける／省く。明記した型や変数名の `infer` はそのまま |
| `--blocks preserve` / `braces` / `indent` | ブロックごとの書き方を保つ／波括弧にそろえる／`:` と字下げで書く。名前付き関数、`if` 文の各分岐、ループ、`binding-else` の `else` 節のうち、文を含むブロックが対象。`=>` で書いた関数はそのまま。クロージャの本体には波括弧を使う |
| `--conditions preserve` / `parenthesized` / `bare` | `if`、`else if`、`while` の条件全体を囲む丸括弧を元のままにする／付ける／省けるものを外す。文と式の両方の `if` に適用する |
| `--function-bodies preserve` / `block` / `expression` | [一つの式を返す名前付き関数](../design/formatting.ja.md#関数の戻り値の書き方を変換する)を元のままにする／`return` を使うブロックにする／`=> 式;` にする |
| `--check` | 整形済みなら終了0、差分があれば終了1。差分は空白と改行も含む |
| `--write` / `-o <file>` | 入力を置換／指定先へ保存。出力方法は `--check` を含めて一つ選ぶ |

v0.14.0 開発版では `--blocks`、`--conditions`、`--function-bodies` が加わり、表記を選ぶ 5 項目の既定値はすべて `preserve` です。例えば `cerune fmt file.ceru --let hide --infer show` は `let n: = 1;` を `n: infer = 1;` に整えます。読込み上限は 8 MiB です。構文・UTF-8・保存エラーも終了1です。

```sh
cerune fmt examples/formatting/blocks.ceru --blocks braces --conditions parenthesized
```

この例では `if free >= group:` が `if (free >= group) {` に変わります。`--conditions bare` で外すのは、条件全体を囲む省略可能な丸括弧です。[計算の順序や値の組み立てに必要な丸括弧](../design/syntax-profile.ja.md#条件全体を丸括弧で囲むか選ぶ)と `for` の丸括弧は残ります。

### プロジェクトの設定で整える

[構文プロファイル](../design/syntax-profile.ja.md)の設定は [`Cerune.toml` の `[syntax]`](../design/project-core.ja.md#プロジェクトで使う-let-の表記を選ぶ) に書きます。`[syntax]` を書くと、`cerune project list --manifest Cerune.toml --json` の `syntax` に既定値を含む 5 項目が表示されます。

`blocks`、`conditions`、`function_bodies` の既定値はすべて `"either"` です。`project check` は両方の書き方を受け付け、整形では元の書き方を保ちます。表記をそろえるときは `blocks` に `"braces"` か `"indent"`、`conditions` に `"parenthesized"` か `"bare"`、`function_bodies` に `"block"` か `"expression"` を指定します。[カウンタの例](../design/project-core.ja.md#カウンタの戻り値を式で書く)では、`function_bodies = "expression"` で `return value + 1;` を `=> value + 1;` に整形します。`let` と `infer` は次の表からそれぞれ選びます。

| 値 | `project check` | `project fmt` とエディタの整形 |
| --- | --- | --- |
| 省略・`"optional"` | 両方の表記を許可 | 元の表記を保つ |
| `"required"` | `let` の不足は束縛の先頭、`infer` の不足は `:` を示す | 必要な語を補う |
| `"forbidden"` | 省く語の位置を示す | その語を取り除く |

以前の開発版で `blocks = "indent"` を指定していたプロジェクトでは、更新後に `binding-else` の `else {` も診断の対象になります。`Cerune.toml` がある場所で、診断されたファイルに合わせて `src/main.ceru` を置き換えてください。[字下げへの変換例](../design/formatting.ja.md#波括弧と字下げを変換する)では `else:` の後に続く文を確認できます。

```sh
cerune project fmt src/main.ceru --manifest Cerune.toml --allow-read .
cerune project fmt src/main.ceru --manifest Cerune.toml --allow-read . --write
cerune project fmt src/main.ceru --manifest Cerune.toml --allow-read . --check
cerune project check --manifest Cerune.toml --allow-read .
```

上から順に整形案を表示し、保存し、整形結果を確認してから、プロジェクトを検査します。`project fmt` の対象はマニフェストのあるディレクトリから `/` 区切りで指定する、自分のソースディレクトリ内の1ファイルです。依存パッケージを整えるには、そのパッケージのマニフェストを指定します。保存時は通常ファイルを選び、元の内容とファイルの識別情報を再確認してから、同じディレクトリに準備したファイルで置き換えます。

[実行例](../../examples/formatting/README.md)と[設計](../design/formatting.ja.md)に意味と出自の検証を記載しています。


## 実行中の標準出力

`run`・`run-ir`・`run-mir`（`--ssa`含む）・`run-vm`は、実行中に標準出力へ渡します。出力先のバッファリングは残り、プログラム終了前に全バイトの配送を保証するものではありません。接続が失敗していなければ、正常終了・言語停止の最後にflushします。先行出力を終了時に再表示しません。

書込み・flush失敗は診断して終了コード1を返します。言語停止と終了時flushの両方が失敗した場合は、両方を表示します。ソースの`flush();`はその位置でflushし、失敗時は後続処理を止めます。標準入力はstd:ioのread_lineで読みます。Windows/Linuxの同期pipe・fileを対象とし、Windows consoleはunsupported-connectionで停止します。[入力契約・実行例](../design/stdin-connections.ja.md)を参照してください。[出力接続の契約](../design/standard-io.ja.md)にAPIと対応範囲を記載しています。

`--diagnostic-format runtime-v1`では、言語停止は従来の`runtime-v1`、書込み・flush失敗は`io-v1`で表示します。I/O記録は操作・要求/受理バイト数・NodeId/Spanを持ち、終了時のhost flushでは`origin=host`です。flushの要求/受理数0はOSへの配送バイト数を表しません。

## 動的文字列の予算

`observe`・`run`・`run-ir`・`run-mir`・`run-vm`・`emit-ir`・`emit-mir`・`emit-bytecode`・`emit-c`・`emit-llvm`・`emit-qbe`・`emit-wat`・`emit-asm`・`emit-obj`・`build native`では`--string-heap-limit <bytes>`を指定できます。既定は67108864（64 MiB）。値は0〜9223372036854775807の十進整数で、省略・重複・負数を拒否します。`fmt`・`check`・`emit-sources`では受け付けません。

生存する動的文字列の内容を数え、共有領域は一度だけ、静的文字列は数えません。再代入中に共存する旧値・新値は両方数えます。コンパイル時評価には独立した64 MiBがあり、この設定では変更しません。物理メモリ全体の上限ではありません。値は生成物に固定され、実行中に変更するAPIはありません。

```sh
cerune run examples/string_concat.ceru --string-heap-limit 1024
cerune emit-llvm examples/string_concat.ceru --target x86_64-unknown-linux-gnu --string-heap-limit 1024 -o concat.ll
```

## 動的配列の予算

同じコマンドで`--array-heap-limit <bytes>`も指定できます。既定値・数値形式は文字列予算と同じで、二つの予算は独立です。要素の計算幅に基づく生存領域を数え、物理メモリ全体の上限ではありません。`fmt`・`check`・`emit-sources`では受け付けません。

動的配列は`run`／`run-ir`／`run-mir`／`run-vm`とIR・MIR・bytecode・C・LLVM・QBE・WAT・ASM・自前Object出力に対応しています。各成果物には使用した配列予算を記録します。LLVM・QBEは未使用の配列型も含め`--target`が必要です。ASM・Objectもターゲットを明示して生成し、外部ツールでリンクします。

```sh
cerune run examples/dynamic_arrays/copy.ceru --array-heap-limit 1024
cerune run-vm examples/dynamic_arrays/copy.ceru --array-heap-limit 1024
```

## 検証

`fmt`以外の各コマンドの`<file>`は入口ファイルです。[モジュール](../design/modules.ja.md)のimportは宣言元のディレクトリから解決し、全依存を検査します。CLIを別ディレクトリから起動してもimport先は変わりません。対象の生成経路に必要な`--target`指定は従来通りです。

### 依存ファイルの観測

```sh
cerune emit-sources examples/modules/main.ceru -o sources.json
```

開発版で[荷物を選ぶ例](../../examples/parcel_types.ceru)を同じ方法で調べると、`type_aliases` に `Mass`、`Predicate`、`Batch` が並びます。`definition` が宣言名、`target` が右辺、`uses` が直接使った[ソース上の位置](../design/type-aliases.ja.md)です。別名があるときだけこの一覧が付きます。

ファイル名と本文を明示的に出力します。JSONの`schema`は`cerune-sources-v1`、`files`は登録順の`id`・`name`・`text`です。`text`は正規化前の正確なUTF-8本文をJSONエスケープで保持します。import/pubのない入力のIDは既存の匿名ソース0、モジュール入力は入口1からです。実行時記録の`file`とそのファイル内の`bytes`を、この本文で照合します。生成プログラムへ本文を埋め込む操作ではありません。`-o`がなければstdoutへ出します。

`run`・`run-ir`・`run-vm`の既定診断は依存ファイルの名前・行・列を表示します。`--diagnostic-format runtime-v1`では数値の`file`を含む記録を出します。コンパイル失敗時は出力成果物を書き換えません。

### エディタで編集中のファイルを調べる

[LSP 3.17](https://microsoft.github.io/language-server-protocol/specifications/lsp/3.17/specification/) に対応したエディタで、言語名を `cerune`、対象を `*.ceru`、起動コマンドを `cerune lsp` に設定します。エディタは標準入出力を通じて、ファイルを開くたび、編集するたびに版番号と本文全体を送ります。

| 操作 | エディタに届く内容 |
| --- | --- |
| 開く・編集する | 構文や型の最初の誤り。修正するとその版の診断一覧が空になります。 |
| 文書内のシンボルを表示する | 編集中の文書に書いた関数の名前と位置。開発版ではレコード、列挙型、型の別名も宣言した順に並びます。 |
| 型の別名の定義へ移動・参照を検索（開発版） | カーソルがある型名の宣言や、その別名を直接使う箇所を表示します。 |
| 文書を整形する | `cerune lsp` は宣言、ブロック、条件、関数の表記を保ちます。`project lsp` はプロジェクトのソースディレクトリ内で [`[syntax]` の 5 項目](../design/formatting.ja.md#プロジェクトでの表記の検査)に沿った編集案を返します。編集案の適用と保存はエディタで行います。 |
| 閉じる | 保存していた本文を解放し、診断を消します。 |

たとえば `print("青🌙");print(missing);` の診断は `missing` に付きます。先頭を 0 として UTF-16 で 19 から 26 の手前までです。古い版が遅れて届いた場合は新しい版を維持します。

[荷物の例](../../examples/parcel_types.ceru)で `count_heavy` の引数 `Batch<Mass>` を見てみましょう。`Batch` で「定義へ移動」を選ぶと `type Batch<T> = [T];`、`Mass` なら `type Mass = i64;` の名前に移動します。`Batch` の「参照を検索」では、引数と `selected` の宣言に付けた `Batch` が見つかります。定義も一覧に含めると合計 3 件になります。

`project lsp` では、登録した入口から読み込むファイルのうち、エディタで開いたソースを移動先に使います。たとえば `units::Mass` を調べるときは、呼出し側と宣言元を開いてください。サーバーは検査に成功した本文から位置を求めます。編集中にエラーが出ると参照一覧を消し、直すと新しい位置を返します。

単一の文書には `cerune lsp` を使います。エディタから届いた本文と同梱の標準モジュールを検査します。複数ファイルにまたがる呼出しを調べるには、起動時に登録名とソースを読む範囲を指定します。[カウンタの例](../../examples/project/Cerune.toml)のディレクトリで、次のコマンドをエディタに設定してください。

```sh
cerune project lsp count --manifest Cerune.toml --allow-read .
```

`src/main.ceru` と `src/counter.ceru` を開きます。後者の `next` を別の名前に変えると、保存前でも `main.ceru` の最初の `counter::next` に診断が付きます。名前を元に戻すか、保存せずに閉じると診断が消えます。

| 入力 | 検査に使う本文 |
| --- | --- |
| 開いているプロジェクトのソース | 読込みが許可された既存ファイルに対応する、ローカルの `file:` URI の最新の全文 |
| 閉じたソース | 次の検査時に読み込んだ保存済みの本文 |
| `pkg:` で参照するライブラリ | 設定で選んだ依存先の本文。固定を有効にした場合は `Cerune.lock` と照合 |
| その他の URI | その文書だけを同梱モジュールと一緒に検査 |

起動時に選べるターゲットは1つです。プロジェクトのソースを開く・編集する・閉じるたびに、入口から参照するファイルを検査し、最初の誤りを知らせます。発生元が閉じている場合は、開いている文書の先頭に、取得できたファイル名と UTF-8 のバイト位置を表示します。マニフェストを変えたら再起動します。保存済みの全ターゲットは `project check` で検査できます。検査中にアプリを実行することはありません。

上限は 1 文書 8 MiB、同時に 1,024 文書、URI と本文の合計 64 MiB です。通信にはヘッダー 8 KiB、JSON 本文 16 MiB の上限があります。部分更新を送った場合や文書の上限を超えた場合は、上限内の全文で開き直します。

### 構文・型の検証

```text
cerune check <file>
```

`cerune check`は、入力されたソースファイルの構文解析、意味検証、型検査を行います。

`check`の成功は、すべての出力経路がそのプログラムに対応することを保証しません。文字列は全経路で使用できます。LLVMとQBEのCLI生成は常に明示targetが必要です。未指定なら設定エラーを診断し、成果物を生成しません。この診断では`-o`で指定した既存ファイルも変更しません。

## Cerune IRの直接実行

```sh
cerune project plan count --manifest examples/project/Cerune.toml
cerune project run count --manifest examples/project/Cerune.toml --allow-read examples/project -- -2
cerune run examples/ir_execution.ceru
cerune run-ir examples/modules/failure.ceru --diagnostic-format runtime-v1
```

`run`はソース（`.ceru`）から共通IRを構築し、その文・式を直接実行します。`run-ir`は同じ処理・オプションを持つ別名です。現在の言語機能に対応し、Bytecodeへの変換・VMへの委譲はしません。`.ceir`テキストの読み込みコマンドではありません。`--target`や`-o`は受け付けません。

正常時は出力をstdoutへ返します。失敗時も先行出力を保持し、stderrへ診断して終了コード1を返します。既定診断は停止理由とソース位置、`runtime-v1`は他経路と同じFailureCode・NodeId・Spanです。命令番号はありません。

従来の`run`によるVM実行を使うスクリプトや性能測定は、`run-vm`へ変更してください。言語の出力・停止記録は共通ですが、既定診断のbytecode命令番号はVM経路だけにあります。

Rust APIは`run_ir(source)`、完成済みIRには`ir_executor::run(&program)`を使います。`IrRunError`は構築失敗と実行失敗を区別し、実行エラーから`output()`・`origin()`・`runtime_failure()`を取得できます。importには`modules::load(path)?.to_ir()`を使います。[責務・制限](../design/ir-executor.ja.md)も参照してください。

### 実行トレースを保存して比較する

```sh
cerune run examples/recursion/factorial.ceru --trace factorial.jsonl
cerune run-mir examples/recursion/factorial.ceru --trace factorial-mir.jsonl
cerune run-mir examples/recursion/factorial.ceru --ssa --trace factorial-ssa.jsonl
cerune run-vm examples/recursion/factorial.ceru --trace factorial-vm.jsonl
```

標準出力は `120` と `1` です。実行と標準出力のflushが終わると、CLIは新規ファイルに18件のイベントと終端行を保存します。各コマンドは階乗の例を1回ずつ実行します。4ファイルの内容はバイト単位で一致します。HIRの別名 `run-ir` でも同じ指定が使えます。

| オプション | 既定値 | 数え方 |
| --- | --- | --- |
| `--trace-event-limit N` | 4096件 | 0以上。呼出し・分岐・復帰・停止を実行順に数える |
| `--trace-byte-limit N` | 1048576バイト | 65以上。UTF-8の各行、LF、終端行を含む。65バイトは最長の終端行の長さ |

上限は `--trace <新しいファイル名>` と一緒に指定します。JSON Linesの各イベントに `schema: "trace-v1"`、1からの `seq`、`event`、HIRの `node`、ソースID `file`、UTF-8バイト範囲 `[start, end)` が入ります。`call`・`return` は関数名、`branch` は条件の真偽、`stop` は停止理由を `code` に持ちます。暗黙の位置では `node` が `null` になります。[実行中に記録する位置](../design/observability.ja.md)

`debug-trace` では、最後の `stop` から操作名と理由を読み取れます。次の例は実行器とトレース付き生成物に共通です。

| 起きたこと | `operation` | `code` |
| --- | --- | --- |
| 呼出し深さの上限を超えた | `call` | `depth-limit` |
| 行のバイト数に 0 を指定した | `read-line` | `invalid-limit` |
| 行の途中に不正な UTF-8 があった | `read-line` | `invalid-utf8` |
| 行が指定したバイト数を超えた | `read-line` | `limit-exceeded` |
| 標準出力へ書き込めなかった | `write` | `write-failed` |
| `flush();` が失敗した | `flush` | `flush-failed` |
| 未接続でバイト列を読もうとした | `read-bytes` | `unconfigured` |
| 読取り先のファイルがなかった | `read-bytes` | `not-found` |
| テキストファイルに不正な UTF-8 があった | `read-text` | `invalid-utf8` |
| 新規保存先に同名のファイルがあった | `write-new`・`write-bytes-new` | `already-exists` |

ファイルの停止記録には操作・理由・ソース位置が残ります。処理済みバイト数とファイルの作成・解放の結果は `file-v1` 診断で確認できます。ファイル名と内容は両方から省きます。LLVM・QBE・Native 用の `emit-trace-runtime` と WAT の参照ホストには、生成に使った Cerune と同じ版を使ってください。以前の WAT ホストで保存すると `operation` が抜ける場合があります。

行入力の記録には失敗した位置が残り、入力本文は含まれません。出力時の診断 `io-v1` には要求・受理バイト数が残ります。たとえば、読取り専用ファイルに接続して `print(12345);` を実行すると、改行込みの6バイトを要求し、受理0バイトで止まります。

終端行の `status` は記録の状態を示します。`complete` は停止を含めて取得したイベントをすべて保存した状態です。件数上限は `event-limit`、ファイル長の上限は `byte-limit`、イベント収集用のメモリ確保失敗は `allocation-failed` です。上限に達した場合は先頭から収まる行まで保存し、プログラムは通常どおり実行します。

保存には未使用のファイル名を指定してください。既存ファイルや書込み失敗は標準エラーの `trace-v1` 診断で確認できます。プログラムの終了コードと停止診断は保持します。途中で書込みが失敗したファイルには不完全な行が残ることがあるため、読込み側は終端行まで確認してください。

### 停止した箇所から実行をさかのぼる

```sh
cerune run examples/recursion/factorial.ceru --trace factorial.jsonl
cerune debug-trace factorial.jsonl --event 6
```

6 件目は 3 回目の `factorial` 呼出しで選んだ分岐です。`taken` は `false` で、次の再帰呼出しに進みます。

| `cerune-debug-trace-v1` の項目 | 読み方 |
| --- | --- |
| `event` | 指定した 1 始まりの番号の記録。番号を省くと最初の `stop`、停止記録がなければ末尾、0 件なら `null` |
| `calls` | その時点の呼出しを内側から順に表示。呼出しと復帰の行には、その関数自身も含む |
| `count`、`recording` | 読めた件数と終端行の状態。たとえばゼロ除算の停止まで記録できれば `complete` |

Rust では `cerune_lang::runtime::trace::file::History::read` にファイルやバイト列を渡し、`at(6)` と `calls_at(6)` で同じ記録を調べられます。読込み上限は 16 MiB、65,536 件です。連番、位置の前後、呼出しと復帰の関数名、終端行を検査します。

[Debug Adapter Protocol](https://microsoft.github.io/debug-adapter-protocol/overview) を使う場合は、エディタから `cerune debug-trace factorial.jsonl --dap` を標準入出力で起動し、`attach` を選びます。設定完了後、最初の記録で止まります。

- `events.jsonl` は 1 行に 1 件を表示する仮想文書です。行にブレークポイントを置き、`continue` と `reverseContinue` で行き来できます。`next`、`stepIn`、`stepBack` の単位は 1 件です。
- スタックで呼出し元を選び、変数欄の `Recorded event` で `node`、`file`、`start`、`end` を調べます。原文と照合するときは実行時と同じ版のソースを使います。
- 操作で動くのは記録の読取り位置だけです。実行時の変数値や式の評価には対応していません。

### 生成Cで同じ実行を記録する

`--with-trace` を付けると、記録先を起動時に指定できるCを生成します。次の例をLinuxまたはmacOSで実行すると、標準出力に `120` と `1` が出ます。生成Cの18件のイベントと終端行は、同じソースを `run --trace` で実行したファイルとバイト単位で一致します。

```sh
cerune emit-c examples/recursion/factorial.ceru --with-trace -o factorial.c
clang -std=c11 -O2 factorial.c -o factorial
./factorial --cerune-runtime-v1 --trace factorial-c.jsonl --
```

Windowsでは生成した実行ファイルを `.\factorial.exe` で起動します。記録先は実行時の作業ディレクトリから指定します。上の件数・バイト上限と `--file-root`・`--process-config` は、利用する接続に応じて同じ専用マーカー内に書けます。`--` の後ろはプログラムの引数です。記録先の新規作成は実行後に行います。先にプログラムが同名のファイルを作った場合はその内容を保ち、標準エラーに保存失敗を表示します。

`--trace-tcp` を加えると、TCP操作ごとの要求数・転送数・EOF・結果と呼出し位置を保存します。`--trace-db` と併用できます。[受信と返信の記録例](../design/tcp-client.ja.md#通信の順序とソース位置を読む)では実際の記録を読めます。`std:net::tcp::lease` の `claim` と `transfer` が成功すると、`lease` に発行番号が入ります。

SQLiteの文とトランザクションも記録する場合は、生成C・LLVM・QBE・Nativeの起動例で `--trace <新しいファイル>` に `--trace-db --db-config db.json` を加えます。[DBの設定と記録例](../design/sqlite.ja.md#複数回のsql呼出しを実行順に読む)

### 生成LLVMで同じ実行を記録する

次の例はLinux x86-64用です。1行目は記録命令を含むLLVM IRを出力し、2行目は記録の保存に使うC11ソースを出力します。Clangに両方を渡して実行ファイルを作ります。

```sh
cerune emit-llvm examples/recursion/factorial.ceru --target x86_64-unknown-linux-gnu --with-trace -o factorial.ll
cerune emit-trace-runtime -o trace-runtime.c
clang --target=x86_64-unknown-linux-gnu -O2 factorial.ll trace-runtime.c -o factorial
./factorial --cerune-runtime-v1 --trace factorial-llvm.jsonl --
```

標準出力は `120` と `1`、記録はHIRと同じ18件と終端行です。Windows x64では両方のターゲット指定に `x86_64-pc-windows-msvc` を使います。生成Cと同じ起動引数で保存先・件数上限・バイト上限を指定できます。子プロセスを使うプログラムでは、そのターゲット用の子プロセスruntimeもリンクします。

### 生成QBEで同じ実行を記録する

Linux x86-64では、次の手順で階乗の例を動かせます。1行目で記録命令を含むQBE ILを保存し、QBE 1.3でアセンブリに変換します。LLVMと同じ記録用runtimeをリンクします。

```sh
cerune emit-qbe examples/recursion/factorial.ceru --target x86_64-unknown-linux-gnu --with-trace -o factorial.ssa
qbe -t amd64_sysv -o factorial.s factorial.ssa
cerune emit-trace-runtime -o trace-runtime.c
clang --target=x86_64-unknown-linux-gnu -O2 factorial.s trace-runtime.c -o factorial
./factorial --cerune-runtime-v1 --trace factorial-qbe.jsonl --
```

標準出力は `120` と `1`、記録はHIRと同じ18イベントと終端行です。Windows x64ではCeruneとClangに `x86_64-pc-windows-msvc`、QBEに `amd64_win` を指定します。記録先・件数上限・バイト上限は実行時に指定します。

### 生成WATで階乗の呼出しを記録する

リポジトリ直下で次を実行すると、参照ホストが `120` と `1` を表示し、18件のイベントと終端行を新規ファイルに保存します。

~~~sh
cerune emit-wat examples/recursion/factorial.ceru --with-trace -o factorial.wat
cargo run --manifest-path experiments/wat_host/Cargo.toml --locked -- factorial.wat --trace factorial-wat.jsonl --
~~~

`--trace-event-limit` と `--trace-byte-limit` はホストの `--` より前に指定します。WABTでバイナリへ変換する場合は `wat2wasm --enable-annotations factorial.wat -o factorial.wasm` とし、ホストへ `factorial.wasm` を渡します。

### 自前Objectで階乗の実行順を照合する

x86-64 Linuxでは、次の手順で自前Objectと記録用のCソースをリンクします。HIRとNativeが出力する `120` と `1` に加え、最後のコマンドで18件のイベントと終端行も比較できます。

~~~sh
cerune run examples/recursion/factorial.ceru --trace factorial-hir.jsonl
cerune emit-obj examples/recursion/factorial.ceru --target x86_64-unknown-linux-gnu --with-trace -o factorial.o
cerune emit-trace-runtime -o trace-runtime.c
clang --target=x86_64-unknown-linux-gnu factorial.o trace-runtime.c -lm -o factorial
./factorial --cerune-runtime-v1 --trace factorial-native.jsonl --
cmp factorial-hir.jsonl factorial-native.jsonl
~~~

Windows x64では両方のターゲットに `x86_64-pc-windows-msvc` を指定し、`-lm` を外して `factorial.exe` をリンクします。`--ssa` を `emit-obj` に加えるとSSAを経たObjectで試せます。同じ命令をアセンブリで読むには `emit-asm --with-trace` を使います。

## Cerune IRの出力

```text
cerune emit-ir <file> [-o <output.ceir>]
```

`cerune emit-ir`は、意味と型が解決されたバックエンド非依存のCerune IRを出力します。

## MIRの独立実行

`run-mir` はソースを HIR から MIR に変換し、検証したブロックと命令を直接実行します。ファイル名の後に `--ssa` を付けると SSA を実行します。変換を一つ試すには `--pass` にその名前を指定します。

```sh
cerune run-mir examples/ir_stages/owned_values.ceru
cerune run-mir examples/ir_stages/ssa_values.ceru --ssa
cerune run-mir examples/ir_stages/ssa_values.ceru --ssa --pass ssa-const-fold-v1
cerune run-mir examples/dynamic_arrays/lowering_order.ceru --array-heap-limit 47 --diagnostic-format runtime-v1
```

`--string-heap-limit` と `--array-heap-limit` で文字列と配列の上限を指定できます。実行に成功すると終了コードは 0、失敗すると 1 です。実行中に停止した場合、`--diagnostic-format runtime-v1` で停止理由とソース位置を調べられます。停止までの標準出力も残ります。MIR の検証エラーや内部エラーは、実行したプログラムの停止理由と区別して報告します。[MIR 実行器](../design/mir-executor.ja.md)と [SSA の直接実行](../design/mir-ssa.ja.md)に詳しい説明があります。

## MIRの観測

`emit-mir` は既定で最適化前の MIR を標準出力に表示します。`-o` を付けると指定したファイルに保存します。`--ssa` を付けると、`original-mir` に元の MIR、`ssa` に SSA への変換結果が入ります。

```sh
cerune emit-mir examples/ir_stages/control_flow.ceru -o control_flow.mir.txt
cerune emit-mir examples/ir_stages/ssa_values.ceru --ssa
```

`Cerune MIR v0.1` には、型付きの局所値、評価順序、基本ブロックとその間の遷移、所有権に関する操作、文字列と配列の上限、変換元の `NodeId`・`SourceId`・`Span` が含まれます。出力を共有するときは、プログラムの識別子と文字列リテラルが含まれる点に注意してください。[IR の変換と検証](../design/ir-stages.ja.md)に各段階の読み方をまとめています。

## 出力成果物の生成

```text
cerune emit-c <file> [--with-trace] [--target <triple>] [-o <output.c>]
cerune emit-llvm <file> --target <triple> [--with-trace] [--annotate-origins] [-o <output.ll>]
cerune emit-clock-runtime [--with-trace] [-o <runtime.c>]
cerune emit-trace-runtime [-o <runtime.c>]
cerune emit-qbe <file> --target <triple> [--with-trace] [-o <output.ssa>]
cerune emit-wat <file> [--with-trace] [-o <output.wat>]
cerune emit-wat-library <file> --export <name> [--export <name> ...] [--include-sources] -o <new-directory>
cerune emit-asm <file> [--with-trace] [--ssa] [--reuse-registers] [--target <triple>] [--annotate-origins] [-o <output.s>]
cerune emit-obj <file> [--with-trace] [--ssa] [--reuse-registers] --target <triple> [--annotate-origins] -o <output.o>
cerune emit-bytecode <file> [-o <output.cebc>]
```

各コマンドが出力する成果物は次のとおりです。

| コマンド | 出力経路 | 現在のターゲット | 成果物 |
| --- | --- | --- | --- |
| `emit-c` | C | 子プロセス実行、SQLite 操作、TCP 通信を含む場合は `--target` が必須 | `.c` |
| `emit-llvm` | LLVM IR | 明示的なWindows x64 / Linux x86-64 | `.ll` |
| `emit-qbe` | QBE IL | 明示的なWindows x64 / Linux x86-64 | `.ssa` |
| `emit-wat` | WebAssembly Text | WebAssembly | `.wat` |
| `emit-wat-library` | [関数公開用 WAT・JS・型宣言・出自](../design/wat-library.ja.md) | WebAssembly | 新規ディレクトリ |
| `emit-asm` | ネイティブアセンブリ | x86-64、Windows / Linux、各OSの呼出規約 | `.s` |
| `emit-obj` | 自前のネイティブオブジェクト | 明示的なWindows x64 / Linux x86-64 | `.obj` / `.o` |
| `emit-bytecode` | バイトコードのテキスト表示 | Cerune VM | `.cebc` |

テキストを出力する`emit-*`コマンドは、`-o`を指定しない場合、観測結果を標準出力へ書き出します。`-o`を指定した場合は、利用者が出力先のパスを決定します。`emit-obj` ではオブジェクトファイルを、`emit-wat-library` では新規ディレクトリを `-o` で指定します。

`cerune emit-asm <file> --target x86_64-unknown-linux-gnu` で Linux 向け、`--target x86_64-pc-windows-msvc` で Windows 向けのアセンブリを生成します。`--target` の既定値はどの OS でも Windows x64 です。`--annotate-origins` で式と命令の対応を注釈とラベルに残せます。[機械語までの観測](../design/native-code.ja.md)も参照してください。

### LLVMのターゲット指定

`--target`は`x86_64-unknown-linux-gnu`または`x86_64-pc-windows-msvc`を受け付けます。深さ超過診断の接続を選ぶため、CLIではプログラムの内容にかかわらず指定が必須です。ホストOSからは推測しません。`--target`と`-o`（`--output`も可）の順序は自由ですが、同じオプションの重複、値の省略、未対応ターゲットはエラーです。

Linux x86-64上での例:

```sh
cerune emit-llvm examples/string_lookup.ceru --target x86_64-unknown-linux-gnu -o target/string_lookup.ll
clang --target=x86_64-unknown-linux-gnu target/string_lookup.ll -o target/string_lookup
./target/string_lookup
```

Windows x64（MSVC CRTとリンカが利用可能な環境）での例:

```powershell
cerune emit-llvm examples/string_lookup.ceru --target x86_64-pc-windows-msvc -o target/string_lookup.ll
clang --target=x86_64-pc-windows-msvc target/string_lookup.ll -o target/string_lookup.exe
.\target\string_lookup.exe
```

CeruneはLLVMの生成だけを行い、Clangや実行ファイルを起動しません。指定は`target triple`に記録されます。下流ツールにも同じターゲットを渡します。Windowsでは数値のみの出力も含めて標準出力をバイナリモードにし、NUL・CR・LFを保持します。詳しくは[文字列の設計](../design/strings.ja.md#llvmでの表現とターゲット)を参照してください。

ライブラリでは`compile_to_llvm_with_target(source, Some(codegen::llvm::Target::X86_64UnknownLinuxGnu))`、または`X86_64PcWindowsMsvc`を使います。既存の`compile_to_llvm(source)`はターゲット未指定のAPIとして残ります。

### QBEのターゲット指定

QBEの`--target`は`x86_64-unknown-linux-gnu`または`x86_64-pc-windows-msvc`です。深さ超過診断の接続を選ぶため、CLIではプログラムの内容にかかわらず必須です。省略・未対応のターゲット・オプションの重複は診断し、既存の出力ファイルを変更しません。実行中のOSから生成先を推測しません。

```sh
cerune emit-qbe examples/string_lookup.ceru --target x86_64-unknown-linux-gnu -o target/string_lookup.ssa
qbe -t amd64_sysv -o target/string_lookup.s target/string_lookup.ssa
cc target/string_lookup.s -o target/string_lookup
./target/string_lookup
```

Windows x64では、QBE 1.3とClang、MSVCのCRT・リンカを用意します。

```powershell
cerune emit-qbe examples/function_arguments.ceru --target x86_64-pc-windows-msvc -o target/function_arguments.ssa
qbe -t amd64_win -o target/function_arguments.s target/function_arguments.ssa
clang --target=x86_64-pc-windows-msvc target/function_arguments.s -o target/function_arguments.exe
./target/function_arguments.exe
```

Linux x86-64 向けでは、診断文のバイト列を `.rodata` に、関数呼出しやデータベース操作の診断文を指すアドレス表を `.data.rel.ro` に置きます。RELRO が有効なとき、ローダーはアドレスを確定してから表を読み取り専用にします。リンク時に `-pie -Wl,-z,text` を付けると、読み取り専用の領域に書き換えが必要な場合に検出できます。Windows x64 向けでは両方を `.rdata` に置きます。

生成物のコメントにターゲットとQBEの`-t`を残します。QBEとリンカの起動は利用側の操作です。ライブラリでは`compile_to_qbe_with_target(source, Some(codegen::qbe::Target::X86_64UnknownLinuxGnu))`、または`X86_64PcWindowsMsvc`を使います。[WindowsのABIと検証](../design/qbe-windows.ja.md)も参照してください。

### WATと直接アセンブリの文字列

`emit-wat-library` は入口の `pub fn` を `--export` ごとに選びます。`-o` の親は既存のディレクトリを使います。既定の4点に加え、`--include-sources` では IR、バイトコード、通常の WAT、依存先を含むソース本文とパスも保存します。

`emit-wat`はWebAssembly固定です。`emit-asm`は明示的にWindows/Linuxを選べ、省略時は従来のWindows固定です。

通常出力を持つWATは`cerune.write_stdout_v1(i64, i32) -> i32`をimportし、最大8バイトの値と受理数・失敗をやり取りします。メモリは公開しません。hostは[版付き出力契約](../design/wat-output-host.ja.md)を実装します。`emit-wat`自体はhostを起動しません。

引数操作を含むWATには[版付き引数host契約](../design/wat-arguments-host.ja.md)が必要です。`emit-wat --argument-count-limit <count> --argument-byte-limit <bytes>`で起動時の上限を生成物へ明示し、実行用の引数列はhostへ別途注入します。

float表示には`format_f32_v1`・`format_f64_v1`も必要です。全長とバイトを整形用の非公開領域へ受け取ってから、通常出力と同じ接続で書き込みます。旧hostは必要なimportがなければinstantiateに失敗します。

実行時検査を持つWATは`cerune.write_error_byte(i32) -> void`もimportします。ホストはこのASCII診断をstderrとして出力し、`unreachable`で停止しても先行stdoutを保持します。[実行時診断の契約](../design/runtime-diagnostics.ja.md)を参照してください。

Windows x64の直接アセンブリは`cerune emit-asm examples/string_lookup.ceru -o target/string_lookup.s`で生成し、`clang --target=x86_64-pc-windows-msvc target/string_lookup.s -o target/string_lookup.exe`でビルドできます。文字列の出力前に標準出力をバイナリモードへ切り替えます。

## Nativeの入力と出自

`emit-asm`／`emit-obj`はHIR→MIR→x86-64 LIRを経て生成します。`--annotate-origins`を付けると、元のNodeId・ファイル内のバイト範囲に加え、MIRのblock・命令番号からLIRへの対応を記録します。Objectでは対応シンボルも保持します。[NativeのMIR変換](../design/native-mir.ja.md)を参照してください。既存のターゲット指定と出力形式は維持します。

## VM実行

```text
cerune run-vm <file> [--process-config <json>]
```

`cerune run-vm`はCerune bytecodeへloweringし、生成された`BytecodeProgram`をCerune VMで実行します。

実行結果は検証や実験に利用できますが、[コンパイラ設計](../design/architecture.ja.md)で定めるHIR・MIR・生成物の観測とは区別します。

実行時エラーがソースコードに由来するbytecode命令で発生した場合、診断にはソース位置とbytecode命令番号の両方を表示します。

```text
cerune: cannot divide an integer by zero at 1:7 (bytecode instruction 0002)
```

対応するソース位置がない場合も、bytecode命令番号は表示します。簡潔な診断には、ソース本文や入力ファイルのパスを含めません。

`run-vm --diagnostic-format runtime-v1`では、言語の検査失敗を停止理由・NodeId・UTF-8バイト範囲を持つ1行の記録で出力します。コンパイル診断やVM内部エラーは従来の形式です。停止前に実行した`print`はstdoutに残します。C・LLVM・QBE・WAT・Windows/LinuxのASMと自前オブジェクトも同じ停止記録を使います。[共通診断の契約](../design/runtime-diagnostics.ja.md)と[意図した停止の例](../../examples/runtime_failures/README.md)を参照してください。

## バージョン表示

```text
cerune --version
```

`cerune --version`はCeruneのバージョンを表示します。

## Ceruneが扱わない外部設定

Ceruneは、次のような外部実験の方針を決定しません。

- GCCとClangのどちらを使用するか
- 外部コンパイラの最適化レベル
- 外部ツールチェーンの対象CPU
- ベンチマーク設定
- 測定方法
- 比較方法

これらはCeruneを呼び出す側が決定し、必要に応じて記録します。

## LLVMの出自を辿る

```sh
cargo run -- emit-ir examples/string_origins.ceru
cargo run -- emit-llvm examples/string_origins.ceru --target x86_64-unknown-linux-gnu --annotate-origins -o string-origins.ll
cargo run -- run examples/string_origins.ceru
```

Windows向けには`--target x86_64-pc-windows-msvc`を指定します。`--annotate-origins`はLLVMだけの任意指定です。通常の出力は従来どおりです。APIでは`compile_to_llvm_with_options(source, llvm::Options { target, annotate_origins: true })`を使います。コメントの意味と対応範囲は[可観測性の契約](../design/observability.ja.md#llvmの出自注釈)を参照してください。

## WATのu64出力

`u64`を表示する成果物は`cerune.print_u64(i64) -> void`をimportします。ホストは符号なし64ビットの十進数とLFを出力します。JavaScriptでは`BigInt.asUintN(64, value).toString()`を使います。[u64の設計](../design/u64.ja.md)を参照してください。

## 自前オブジェクトの生成

`emit-obj`は`--target x86_64-pc-windows-msvc`または`x86_64-unknown-linux-gnu`と`-o`を必須とします。外部ツールなしでCOFF/ELFを生成し、標準出力へバイナリは書きません。`--annotate-origins`で出自ラベルを残せます。誤ったオプションやコンパイル診断では既存出力を変更しません。リンク・実行は別の明示操作です。[自前エンコーダ](../design/native-encoder.ja.md)を参照してください。ライブラリでは`compile_to_native_object(source, target, annotate_origins)`が`Vec<u8>`を返します。

## WATの明示flush

`flush();`を含む成果物は`cerune.flush_stdout_v1() -> i32`をimportします。hostは成功で0、失敗で0以外を返します。失敗すると`write_error_byte`へ`io-v1`記録を送りtrapします。importがないhostはinstantiateに失敗します。memoryは公開しません。
