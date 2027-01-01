# 実行経路とbuild / releaseの責務

[English](owned-routes.en.md) · [Issue #81](https://github.com/Cerune-Lang/Cerune/issues/81)

## 方針と現状

Ceruneが完成成果物と実行契約を定義する経路はIR・VM・Nativeの3つです。
`build`はその経路で利用できる完成成果物を作り、`release`は配布向けに構成します。
実行方式や暗黙の最適化を選ぶ操作ではありません。

現行実装には`run`／`run-ir`、`run-mir`、`run-vm`、各`emit-*`と、[観測bundleを保存する`observe`](observation-bundle.ja.md)があります。
[Native build](native-build.ja.md) で実行ファイルを作り、[Native release](native-release.ja.md) で配布できます。v0.12.0 で加わった IR と VM の保存機能は、数値、真偽値、文字列、最大 8 次元の配列、レコード、列挙値を扱えます。[v0.13.0](../distribution/v0.13.0-notes.ja.md) では、標準モジュールや複数ファイルを使うプログラムを保存し、[配布時と受取時に内容を検査](#保存したプログラムを配布する)できます。[Lean と K への出力](lean-k-verification.ja.md)は研究段階です。
以下の図の破線は計画を示します。言語機能の対応状況は経路ごとに別途管理します。
動的配列はIR・MIR・VM・C・LLVM・QBE・WAT・Windows/Linux ASM・自前Objectで対応済みです。[IR段階設計](ir-stages.ja.md)のMIR生成・独立実行は実装済みです。これは新しいbuild／releaseの配布routeを確定するものではありません。

## 利用できる操作と検討中の提案

[#81 の検討記録](https://github.com/Cerune-Lang/Cerune/issues/81#issuecomment-8161266396)から、各提案の利用例と検証方法をたどれます。

| 操作 | 役割・状態 |
| --- | --- |
| `run`／`run-ir`、`run-mir`（`--ssa`含む）、`run-vm` | 実装済み。選んだ表現を独立した実行器で評価 |
| `emit-*`／`observe` | 実装済み。表現を生成・保存。observe自身は実行しない |
| `show` | [#730](https://github.com/Cerune-Lang/Cerune/issues/730) の提案。型や評価順、どの条件で停止するかを読みやすい表記で示す |
| `run --via` | [#731](https://github.com/Cerune-Lang/Cerune/issues/731) の提案。外部ツールで生成物を実行し、失敗した段階や言語上の停止を報告 |
| `backends` | [#732](https://github.com/Cerune-Lang/Cerune/issues/732) で追加。組み込んだ生成先、出力形式、対象環境、外部ツールの用途を確認 |
| `build native` | 実装済み。明示target・Clangで実行ファイルと生成・リンク記録を構築 |
| `release native` | 実装済み。成功済みbuildを直接runtime要求・SHA-256とともに配布ディレクトリへ保存 |
| IR/VM の `build`、`inspect-image`、`run-image` | 単一ファイルと登録アプリで、数値・真偽値・文字列・配列（最大8次元）・`type`・`enum` に対応。コンパイラは[タプル](#タプルを保存して実行する)、[関数値の呼出し](#関数を値として渡して呼び出す)、[`attempt` によるゼロ除算からの回復](#ゼロ除算を受け取って処理を続ける)も扱える。[配布と受取時の検査](#保存したプログラムを配布する) |

ownedかどうかは外部ツールの有無ではなく、成立条件・成果物・互換性・失敗・実行をCeruneがどこまで管理するかで判断します。**owned・実装済み・この環境で利用可能・指定targetへbuild可能・ここで実行可能は別の状態です。** routeと成果物種別も分けます。

Parsing（読み方）、Semantics（意味）、Realization（意味の具体化）、Execution（実行環境との接続）は責務の区分であり、必ず一度ずつ通る固定工程ではありません。追加backendでも生成結果が共通の意味を守る責任は残ります。Web UIへの接続だけを理由にJavaScript backendを必須にはせず、ホスト接続／WASMとの関係から判断します。

## 経路図

```mermaid
flowchart LR
    S["Cerune source"] --> F["共通frontend<br/>名前・型・generic・match・所有の展開"]
    F --> IR["完成済みCerune IR"]
    IR --> OIR["emit-ir"]
    subgraph Owned["Ceruneが責任を持つ経路"]
        IR --> R["IR Executor<br/>run / run-ir"]
        IR --> IB["build ir → IR Image"]
        IB --> IL["検証・load → IR Executor"]
        IB --> IP["release ir → 配布構成"]
        IR --> BC["Bytecode"]
        BC --> VM["VM<br/>run-vm"]
        BC --> VB["build vm → Bytecode Image"]
        VB --> VL["検証・load → VM"]
        VB --> VP["release vm → 配布構成"]
        IR --> MIR["非SSA MIR"]
        MIR --> RMIR["MIR Executor<br/>run-mir"]
        MIR --> X["x86-64 LIR<br/>命令選択・配置・呼出規約"]
        X --> A["型付きNativeProgram"]
        A --> E["SASHIMIエンコーダ"]
        E --> OBJ["COFF / ELF Object"]
        OBJ --> NB["build native<br/>Clangリンク → 実行ファイル"]
        NB --> NP["release native → 配布ディレクトリ"]
    end
    MIR --> OMIR["emit-mir"]
    BC --> OBC["emit-bytecode"]
    A --> OA["emit-asm"]
    OBJ --> OO["emit-obj"]
    subgraph Emit["emit-only：外部でのビルド・実行・証明検査"]
        IR --> EXIST["C / LLVM / QBE / WAT"]
        EXIST --> OUT["emit-c / emit-llvm / emit-qbe / emit-wat"]
        IR -.-> FUT["候補：Rust / JavaScript"]
        FUT -.-> FUTOUT["emit-rust / emit-js"]
        IR -.-> PROOF["検証実験：Lean / K"]
        PROOF -.-> PROOFOUT["提案：emit-lean / emit-k"]
    end
```

実行とImage構築は分岐します。buildのためにプログラムを実行しません。
型付きNativeProgramからAssembly表示とObjectを生成します。Assemblyテキストを再解析せず、外部アセンブラも必須にしません。

## 操作と完成成果物

| 操作 | 契約 |
| --- | --- |
| `emit-*` | 特定段階の表現を明示的に取り出す。観測・後続処理の入力であり、完成品とは限らない |
| `build ir` / `build vm` | 形式と実行規則の版、入口、命令、資源上限、ソース位置と本文を新規 JSON ファイルに保存 |
| `build native` | 明示target・Clangで実行ファイルを構築し、生成過程とリンク記録を保存。[契約](native-build.ja.md) |
| `release native` | 成功済みbuild、直接runtime要求、SHA-256、実行案内を保存。システムライブラリは対象環境へ要求 |
| `release ir`・`release vm` | 保存ファイル、目録、SHA-256 を出力。`inspect-release` で照合 |

`emit-ir` と `emit-bytecode` で保存する `.ceir` と `.cebc` は、命令を人が調べるためのテキストです。`run-image` には上記の JSON を指定します。

IR・VM成果物の実行には互換ランタイムが必要です。releaseにランタイムを同梱するか、利用環境へ要求するかは明示的な配布方式にします。
Native初版の完成成果物は**実行ファイル**です。明示したClang driverでリンクし、対象OSのシステムruntimeを要求します。ライブラリ成果物、別リンカ、自作リンカは今回含みません。

## 外部ツールの起動と検証

[`cerune backends --json`](../reference/cli.ja.md) の `can_emit` は、このコンパイラがその形式を生成できるかを示します。`link` と `run` の `unchecked` は、利用者が実際のツールと実行環境で確認する項目です。例えば次の4行で、生成後のどの段階が成功したかを確かめられます。

```cerune
import "std:env" as env;
print(7);
count: i64 = env::arg_count();
print(42 / count);
```

Windows x64 では、検索パスを空にしても通常のビルドで C・LLVM・QBE・WAT の4形式を生成できました。その後、外部ツールを明示して次の結果を得ました。

| 操作 | 観測した結果 |
| --- | --- |
| 存在しないパスのツールを指定 | 起動時に `ENOENT`。プロセスの終了値はありません。 |
| C・LLVM・QBE のオブジェクトをリンクするときに未定義のシンボルを要求 | LLD が終了値 1 を返し、実行ファイルの生成前に停止。 |
| 通常の設定でリンクし、WAT は WebAssembly に変換してから、引数 `x` で各プログラムを実行 | VM と4形式が順に `7`、`42` を表示して終了。 |
| 引数を省いて再実行 | 全経路で `7` の後に `division-by-zero`。LF の原文で NodeId 20、バイト範囲 `72..82`。 |

Clang と LLD は 22.1.8、QBE は 1.3、WABT は 1.0.39、Node.js は 26.8.1 を使いました。異常終了の数値や診断末尾の改行は実行環境によって変わるため、試験では停止前の出力、理由、位置を照合し、終了値も記録します。

C・LLVM・QBE・WAT は現在 emit-only です。利用者が生成物を外部ツールに渡して実行します。Cerune の開発時には、**生成物の実行結果が IR の意味を保つか**を試験します。[#731](https://github.com/Cerune-Lang/Cerune/issues/731) では、対応環境・成果物・起動方法・失敗の扱いを定めた経路に `run --via` を追加する案を検討しています。

[Lean と K の実験](lean-k-verification.ja.md)では、検証用のプログラムが外部ツールを起動します。`emit-lean` と `emit-k` は、検証に使う定義や項を保存するコマンドの候補です。

Nativeは外部リンカを使ってもCerune-ownedです。Ceruneが明示したツール・引数・ターゲット・ABI・必要なライブラリと、完成成果物の契約を管理します。
実行中のOSからターゲットや出力方式を黙って選びません。必要なツールの欠落、リンク失敗、対象環境での実行失敗は区別します。

開発用テストでは、既知の期待値、IR・VM との比較結果、対象環境での Native の実行結果を残し、未実行の経路を明記します。

## 計算したいプログラムをファイルに保存する（#81）

[合計を求める例](../../experiments/images/triangular.ceru) は、0 回の反復で 0、1 から 10 までの和で 55 を表示します。次の手順で 2 つのファイルを作ります。出力先に新しいファイル名を指定してください。

```sh
cerune build ir experiments/images/triangular.ceru --include-sources -o sum.ir.json
cerune build vm experiments/images/triangular.ceru --include-sources -o sum.vm.json
cerune run-image ir sum.ir.json --trace ir.jsonl
cerune run-image vm sum.vm.json --trace vm.jsonl
```

```text
triangular.ceru → 型を確認した HIR ┬→ sum.ir.json → 宣言と式の型を検査 → IR 実行器
                                └→ VM 命令 → sum.vm.json → 飛び先とスタックを検査 → VM
```

`build` は命令を保存するところまで進みます。`run-image` は保存された命令を実行します。ソースを移動してからも、実行結果と呼出し記録を照合できます。**両方のファイルにソース全文が入ります。** 診断の行と列を確かめるために使うので、作成時に `--include-sources` を明示します。実行するファイルは、作成者と内容を確認したものを選んでください。型検査に合格しても、反復が終わることや作者の身元までは保証できません。

### 保存した命令とソースを実行前に調べる

先ほど保存したファイルに次のコマンドを使えます。

```sh
cerune inspect-image ir sum.ir.json
cerune inspect-image vm sum.vm.json --json
```

`run-image` と同じ読込み検査が通ると、合計の例では `stdout.print` が一覧に一度だけ現れます。実行時に表示する 0 と 55 は `run-image` で確認できます。検査は保存ファイルだけで完結し、元のファイルを移動した後も使えます。

| 知りたいこと | `--json` のどこを見るか |
| --- | --- |
| 手元のファイルが配布元の記録と同じか | `image_bytes` と `image_sha256`。末尾の空白を含むファイル全体で計算する |
| どの実行器で読めるか | `route`、`format_version`、`semantics_version`。旧版を読んだときも保存された版を表示する |
| 手元のプロジェクトと同じソースが入っているか | `sources.source_sha256` を `cerune project check --manifest Cerune.toml --allow-read . --sources --json` の `sources.<アプリ名>.source_sha256` と照合する。個々の ID、ファイル名、種類、UTF-8 バイト数、SHA-256 は `sources.files` に並ぶ。標準モジュールには名前と版が付く |
| どこまで資源を使えるか | `limits` に関数呼出しの深さ、文字列と配列に使えるバイト数が入る |
| どんな入出力の命令を含むか | `operations` に入口と全関数の操作名が重複なく並ぶ。呼び出さない関数や実行されない分岐も含む |

例えば、[ファイルのコピー](../../examples/project_permissions/src/copy.ceru)で `file.read-text` が見つかったら、`examples/project_permissions` で `cerune project plan copy --manifest Cerune.toml` を実行して、読めるファイル名を確認します。ファイルや子プロセスの許可は実行者が起動時に指定します。標準入力を使うアプリでは `stdin.read-line` を確認し、ファイルから起動するときに `--allow-stdin` を指定します。

ソースの一致で確認できるのは、同梱された名前と本文です。命令の差し替えを検出するには、信頼する配布元から入手した **ファイル全体の SHA-256** と照合してください。依存先のロックファイルは作成元のプロジェクトで確認します。[読込み試験](../../tests/main_entry/inspect_image.rs)では、検査中にプログラムが出力やファイルを作らないことも確かめています。

### 現在保存できる計算

[v0.12.0 の対応表](https://github.com/Cerune-Lang/Cerune/blob/v0.12.0/docs/design/owned-routes.ja.md#現在保存できる計算)は IR 26・VM 21 までを扱います。この版では定数の初期値に整数リテラルを使い、固定長配列は各次元64要素、ソースは合計16 KiB、保存する JSON は128 KiBまでです。v0.13.0 では標準モジュールの本文も保存できます。

| 項目 | v0.13.0 で保存・再実行できる範囲 |
| --- | --- |
| 入口 | 単一ファイルのトップレベル文、または引数のない `fn main() -> void`。登録アプリの入口は `main`。関数だけを保存して Rust から呼ぶことも可能 |
| 数値 | 符号付き・符号なしの 8・16・32・64 ビット整数、`f32`・`f64`。同じ型の値で四則演算と比較が可能。符号付き整数と浮動小数点数には単項 `-` も使える |
| 整数の演算 | 余り `%`、ビット演算 `~`・`&`・`\|`・`^`、シフト `<<`・`>>`、`wrapping_add`・`wrapping_sub`・`wrapping_mul` |
| 整数の型変換 | `u32(x)` と `convert<u32>(x)`。変換先に収まらない値は、その式で `integer-conversion-out-of-range` として停止 |
| 浮動小数点数を含む型変換 | `f32(x)`、`convert<f32>(x)` で値を保つ変換と、`round_ties_even<i32>(x)` などの丸めを指定する変換。`std:num::float` の10進小数の読取りにも使用 |
| 真偽値 | `bool` の否定 `!` と比較 `==`・`!=` |
| 短絡評価 | `&&` は左辺が `true` のとき、`\|\|` は左辺が `false` のときにだけ右辺を評価 |
| 文字列 | リテラル、変数、関数の引数と戻り値、`concat`、`print`、`==`、`!=`、`byte_len`、添字によるバイト参照、`std:string` の UTF-8 復号 |
| 固定長配列 | 各次元に1〜128要素。数値、真偽値、連結した文字列、レコードを格納できる。要素の読取り・代入、`array_len`、コピー、関数への引渡しと返却 |
| 動的配列 | 数値、真偽値、文字列、レコードの配列。レコードにも動的配列を格納できる。要素の読取り・代入、関数への引渡しと返却、`array_len`、`array_copy`、`array_copy_range`、`array_append`、`array_capacity`、`array_reserve`、`array_try_push` |
| 読み取り専用スライス | `borrow` で配列全体や一部を関数へ渡し、`array_copy` で必要な要素を手元に残す |
| 文 | 宣言、再代入、`print`、`if`、`while`、初期化・条件・更新を持つ `for`、`break`、`continue`、関数呼出し、`return`。関数の戻り値は上記の値または `void` |
| [`defer`](../../src/ir/image/tests/defer.rs) | 引数は登録時の値を使う。[予約の例](../../examples/scope_exit.ceru)では2件目の予約に失敗して `?` で戻ると1件目だけを解放し、両方に成功すると2件目、1件目の順に解放する |
| 入出力 | 行入力、引数、`std:fs` のテキストと `std:fs::bytes` のバイト列の読取り・新規保存、`std:process::run` の同期実行、`std:process::task` の非同期実行と `std:process::session` の起動通知。接続と引数は実行時に指定 |
| 多次元配列 | 固定長と動的を組み合わせて最大8次元。固定長が連続する部分は長さの積が4,096まで。[固定長配列の中の動的な行もコピーできる](#固定長配列の中の動的な行をコピーする)。動的な行には実行時の配列用メモリ上限が適用される |
| `type` で宣言した型 | 値の作成、既定値の評価、`..元の値` によるコピーと更新、フィールドの読取り、引数と戻り値。入れ子は8段、展開後の値は4,096要素まで |
| [タプル](#タプルを保存して実行する) | `(1, true)`、1要素の `(4,)`、入れ子、関数の戻り値と分解束縛。レコードと合わせて入れ子は8段、展開後は4,096要素まで |
| `enum` と `match` | 値の大きさには選択肢番号と全選択肢のフィールドを含め、展開後の合計は4,096要素まで。条件付きの分岐、値を返す `match` 式、binding-else、`type` と `enum` の表示。`[string; 2]` に `concat` の結果を入れた列挙値もコピーできる |
| 保存と実行の上限 | 入口、依存先、標準モジュールを含めて64件。[複数ファイルのアプリ](#複数ファイルのアプリを保存する)では利用者のソースが合計192 KiBまで、標準モジュールが1件32 KiB、合計64 KiBまで。[保存形式](#同じ表示を65回書くとどの形式になるか)に応じて JSON は最大8 MiB。呼出し深さは1〜128。ファイル名・本文・資源の上限も保存 |
| 型引数と配列長 | 対応済みの型と命令に展開した `type`・`enum`・関数。明示した引数と推論に使った式の位置を保存 |
| 定数 | 整数リテラル、整数定数の参照、整数同士の型変換、符号反転、四則演算、剰余、ビット演算、シフト、ラップ演算。宣言と配列の型で使った位置を保存。真偽値、文字列、浮動小数点数、固定長配列、レコード、列挙値にも対応。初期値には列挙値に対する簡単な `match` 式、`f64(5)`、`byte_len("ab")`、配列定数の `array_len` や `array_len([1, 2])` も使える |
| [定数の比較と分岐](#定数の比較と分岐を読み戻す) | 固定長配列・レコード・列挙値の `==` と `!=`、値を選ぶ `if` 式 |
| [定数関数の引数](#選んだ整数を定数関数に渡す) | 定数の初期式で、列挙値に対する `match` が選んだ `i64` を `const fn` に渡せる |
| [文字列を扱う定数関数](#パケット名の配列を読み戻す) | `string` や `[string; 2]` を引数や戻り値に使える。関数内では `concat` で文字列をつなぎ、`byte_len` でバイト数を求められる |
| [レコードを扱う定数関数](#気温を記録したパケットを読み戻す) | `type` で宣言したレコードを受け取り、フィールドを読んで、新しいレコードを返せる |
| [関数値の呼出し](#関数を値として渡して呼び出す) | `invoke` で呼ぶ関数型ごとに候補は 1〜16 個。名前付き関数と無名関数の両方で、値を返す呼出しと `void` に対応。無名関数は数値・真偽値・文字列を取り込める。引数と戻り値には数値・真偽値・文字列・タプル・レコード・列挙値を使える。開発版ではレコードとスライスを借りて読める |
| [`attempt` で計算結果を受け取る](#ゼロ除算を受け取って処理を続ける) | 整数演算、真偽値の式、配列の要素の読取り、浮動小数点数から整数への変換などを扱える。関数内の条件分岐やループで計算が失敗したときも、呼出し側で理由と式の位置を調べられる |
| 未対応の例 | 列挙値の二次元配列 `[[string; 1]; 1]` に `concat` の結果を入れる例。[#733](https://github.com/Cerune-Lang/Cerune/issues/733) の通信・DB・外部 C 関数 |
| 標準モジュール | [`std:option` の例](../../experiments/images/optional_byte.ceru)で型の宣言と利用箇所をたどれる。保存できる範囲は読み込んだ全関数の命令で決まる |

### 保存したプログラムで複合値を比較する

[section.ceru](../../experiments/images/section.ceru) はファイル内の位置と長さを `Section` にまとめ、`Option<Section>` を比較します。リポジトリの先頭で実行すると、各経路で `true`、`false`、`true` の順に表示します。同じ範囲、開始位置が異なる範囲、`Some` と `None` の違いを順に確かめられます。

```sh
cerune build ir experiments/images/section.ceru --include-sources -o section.ir.json
cerune build vm experiments/images/section.ceru --include-sources -o section.vm.json
cerune run-image ir section.ir.json
cerune run-image vm section.vm.json
```

`emit-ir` で `aggregate-equality` を探すと、`==` や `!=` を書いた位置と比較関数をたどれます。左右の式は左から一度ずつ評価します。配列は長さと要素、レコードは各フィールド、列挙型は選択肢の番号と選ばれた項目の値を比較します。最初の不一致で比較を終えます。

[読込み試験](../../src/ir/image/tests/equality.rs)では比較関数の引数2個が同じ型で、結果が `bool` になることと、配列の比較を続ける命令の位置を確認します。[複合値の作例](../../examples/aggregate_comparison.ceru)の `const SAME` では、読込み時に[定数の宣言に記録した比較式](#定数の比較と分岐を読み戻す)から結果を確かめます。

[配列を含む列挙値の試験](../../src/ir/image/tests/enum_arrays.rs)では、検証計画を読み取れた場合だけ項目をコピーします。失敗した場合の配列は長さゼロです。`empty().rows` のように関数の戻り値から配列を取り出すときは、配列を保持してから戻り値を解放する順番も検査します。

ループに入る前に配列の長さを読み、ループ内で配列を入れ替える[入れ子の配列の例](../../examples/dynamic_arrays/nested.ceru)も保存できます。読込み時に、次の反復やループを抜けた先で、入替え前の値を借りたまま読み出す命令があれば拒否します。

[型推論の例](../../examples/formatting/infer.ceru)では、固定長配列の一部を借りて読み、その後で文字列リテラルを表示します。リテラルは実行中ずっと有効です。[読込み試験](../../src/ir/image/tests/owned.rs)では、同じループに `concat` で作った文字列を加えた場合に、解放命令の欠落を検出できることも確認します。

[Paletta の公開関数一覧](https://github.com/Cerune-Lang/Paletta/blob/6f7c8c565c9620c456c897316b583e01acd69889/lib/exports.ceru)では、関数ごとに引数の型名を `[string]` で持ちます。このプログラムを保存し、読み戻すときは、IR と VM の両方で次の点を検査します。

- 読取りに失敗した場合、使わない関数一覧の長さは 0 です。空の一覧を作るために用意する仮の行も、引数の数が 0 であることを確認します。
- `array_try_push` で追加するときは、空きがある場合だけ関数名を保持し、引数を先頭から末尾までコピーします。各フィールドの読取り元と書込み先をたどるため、同じ型の項目を取り違えた保存データも検出できます。

v0.14.0 開発版では、レコードの中にあるレコードも同じ手順でたどれます。例えば `Pair` の `left` と `right` がそれぞれ `Row` で、`Row.values` が動的配列のとき、左の配列をコピーした結果から左の行を作り、右も同じ手順で作ります。読み込み時には、完成した 2 行がそれぞれ元の位置に入ることまで検査します。[行のコピーと保存の試験](../../src/ir/image/tests/enum_arrays.rs)で、左右を入れ替えたデータを検出する方法を確認できます。

[Luve](https://github.com/Cerune-Lang/Luve/tree/cb0c8cd7034e6da5be87bbb58fb1c9ebe8077b31) の `luve-exports` で試すには、[起動計画](project-core.ja.md#既存のアプリを登録する)で `native.json` と `wat.json` を確認します。Luve のルートで次のコマンドを実行すると、テスト用の要求に対して8件の応答が返ります。`$pin` は確認した許可一覧の SHA-256 です。

```sh
cerune project build ir luve-exports --manifest Cerune.toml --allow-read . --include-sources -o exports.ir.json
cerune run-image ir exports.ir.json --manifest Cerune.toml --target luve-exports --permissions-sha256 "$pin" --file-root tests/exports --allow-stdin < tests/exports.jsonl
```

### 引数一覧を持つ関数の登録

[Ribuné の関数宣言](https://github.com/Cerune-Lang/Ribune/blob/adf36e16ef26448f9a8507c361ab71e2ce01909a/src/model.ceru#L55-L65)を例に、`array_try_push(headers, header)` で関数を一つ登録するときの処理を見てみましょう。`header.parameters` には、引数の名前や型を記録した `Binding` が並びます。空きがあれば、引数を順番にコピーして登録します。その後で元の `header` を書き換えても、登録した関数の引数はそのままです。満杯ならコピーに入る前に `false` が返ります。

v0.14.0 開発版では、保存した IR と VM の両方で、配列から読んだ要素がどの欄に書き込まれるかを検査します。

| 登録する値の欄 | 要素をコピーするときの処理 |
| --- | --- |
| `Header.parameters: [Binding]` | 引数を一つコピーするたびに、引数名の文字列を保持する |
| `Body.code: [Instruction]` | [命令の種類と値](https://github.com/Cerune-Lang/Ribune/blob/adf36e16ef26448f9a8507c361ab71e2ce01909a/src/ir.ceru#L13-L42)をまとめてコピーする。命令が参照する文字列はソース上の位置で表す |

この方法で保存できるのは、配列の要素がさらに動的配列を持たない場合です。[読み込みのテスト](../../src/ir/image/tests/enum_arrays.rs)では、引数のない関数や、同じ型の二つの値を取り違えた保存データも扱います。

### 保存したアプリにファイル操作を許可する

Windows と Linux で [`copy`](../../examples/project_permissions/src/copy.ceru) を試します。アプリは `note.txt` を読み、`copy.txt` を新規作成して、コピーしたバイト数を表示します。

1. `examples/project_permissions` に移動し、空のディレクトリ `data-ir` と `data-vm` を用意します。両方に同じ UTF-8 の `note.txt` を置きます。例えば改行なしの `桜` は3バイトです。
2. 最初のコマンドで [許可一覧](../../examples/project_permissions/Cerune.permissions.toml)を確認します。読取りが `note.txt`、新規作成が `copy.txt` であることを確かめ、下の `<SHA-256>` を表示された `permissions-sha256` の値に置き換えます。
3. 保存後にそれぞれのアプリを起動します。両方とも `3` と表示し、それぞれのディレクトリに `桜` を保存します。同じ場所で再実行すると `already-exists` で止まり、先に作ったファイルが残ります。

```console
cerune project plan copy --manifest Cerune.toml
cerune project build ir copy --manifest Cerune.toml --allow-read . --include-sources -o copy.ir.json
cerune project build vm copy --manifest Cerune.toml --allow-read . --include-sources -o copy.vm.json
cerune run-image ir copy.ir.json --manifest Cerune.toml --target copy --permissions-sha256 <SHA-256> --file-root data-ir --diagnostic-format runtime-v1
cerune run-image vm copy.vm.json --manifest Cerune.toml --target copy --permissions-sha256 <SHA-256> --file-root data-vm --diagnostic-format runtime-v1
```

`--allow-read` はビルド時にソースを読むために使います。起動時には保存ファイルと `Cerune.toml`、`Cerune.permissions.toml` を使います。実行者は信頼できる保存ファイルを選んでください。SHA-256 で照合するのは許可一覧の全文です。入口のパスはアプリの指定間違いを見つけるために照合します。

| 実行時の指定 | いつ何が起きるか |
| --- | --- |
| プロジェクトの指定をすべて省く（`--image-stdin` を含む）、または子プロセスだけを許可する | 最初のファイル操作で `unconfigured`。その前の出力を保持 |
| 許可一覧を指定して接続先を両方省く、必要な指定が欠ける、入口や許可一覧が変わる | アプリの実行前に停止 |
| 4項目が揃い、入口と許可一覧が一致 | 指定したディレクトリ内で `file-read` と `file-create` を操作ごとに照合。対象外の名前や操作は `permission-denied` |

`std:fs` は UTF-8、`std:fs::bytes` は任意のバイト列を扱います。[読込み試験](../../src/ir/image/tests/files.rs)では命令の位置と引数の順番を検査します。[実行試験](../../tests/modules/project_image_files.rs)では、空ファイル、不正な UTF-8、上限超過も含め、出力、`file-v1` の停止理由と位置、実行記録、作成後のバイト列をソース実行と照合します。

### 保存したアプリで子プロセスを実行する

`std:process::run` を含むプログラムを IR 44・VM 38 以降で保存できます。たとえば [Paletta](https://github.com/Cerune-Lang/Paletta) は `compiler` という名前でコンパイラを起動し、検証結果を比較します。Windows または Linux で、Paletta の手順に従って `target/process.json` と入力用の `examples` を用意します。`project plan` で許可する操作を確認し、`<digest>` を許可一覧の SHA-256 に置き換えてください。

```text
cerune project build ir paletta --manifest Cerune.toml --allow-read . --include-sources -o paletta.ir.json
cerune project plan paletta --manifest Cerune.toml --json
cerune run-image ir paletta.ir.json --manifest Cerune.toml --target paletta --permissions-sha256 <digest> --file-root examples --process-config target/process.json -- list plan.json
```

実行者は保存ファイルと起動するプログラムを事前に確認します。`--permissions-sha256` は許可一覧の変更を検出します。保存ファイルにはソースと命令が含まれるため、ソースに書いた文字列も残ります。実行ファイルのパス、環境変数、資源の上限は起動時に渡す設定から取得します。

| 起動時の指定 | `run` の結果 |
| --- | --- |
| `--process-config` を省略 | `Unconfigured` を受け取り、呼出し元が次の処理を選べる |
| 登録した名前がアプリの `process-targets` に含まれない | `Unregistered` を受け取る |
| 許可一覧と設定に同じ名前がある | 指定した上限内で実行し、終了状態、標準出力、標準エラー、入出力のバイト数と回収結果を返す |

アプリの入口や許可一覧が変わった場合は、設定を開く前に停止します。ファイルへのアクセスも必要なときは `--file-root` を併用します。`--image-stdin` はファイルと子プロセスの接続を省いた実行に使います。

接続して再実行するたびに、子プロセスは実際に起動します。[6経路の比較試験](../../src/runtime/process/tests/execution.rs)では同じテスト用応答を渡し、出力・呼出し位置・順序・時間切れ後の動作を照合します。[読込み試験](../../src/ir/image/tests/process.rs)では標準モジュールの本文、呼出し位置、要求と結果の型、借用の指定を書き換えて拒否を確認します。

### Git の読取り中に画面を操作する

`std:process::task` を使うプログラムの保存に IR 48・VM 42 から対応しています。[Repolarium の画面](https://github.com/Cerune-Lang/Repolarium/blob/492f04ca2c40ce487e68d4460533c3ff7a2c1126/src/board.ceru#L257)では、Git を起動すると受付番号が返り、読取り中に次のリポジトリを選べます。タイマーが届くと番号を使って結果を調べ、最初に依頼したリポジトリの行を更新します。

| プログラムでの操作 | 実行時に起きること |
| --- | --- |
| `start(request)` | 起動時に許可した対象に処理を依頼し、受付番号と状態を返す。接続を省いた場合は番号 0 と `Unconfigured` を返す |
| `wait(id)` | 完了まで待ち、状態を返す。結果は次の `poll` で受け取れる |
| `cancel(id)` | 取消を依頼する。回収までの状態は [非同期処理](async-io.ja.md) を参照 |
| `poll(id)` | 状態を調べ、完了または取消済みなら結果を一度だけ取り出す。回収済みの番号は `Unknown` になる |

保存するのはプログラムとその出自です。起動先の許可は[同期実行と同じ手順](#保存したアプリで子プロセスを実行する)で与えます。再実行すると受付番号の管理も最初から始まり、起動を依頼した箇所で子プロセスが新たに動きます。

接続を省いた動作は、リポジトリの先頭で次のように試せます。2行の `ir` をどちらも `vm` にして、新しいファイル名を指定すると VM でも試せます。

```sh
cerune build ir examples/process_execution/async_registered.ceru --include-sources -o task.json
cerune run-image ir task.json
# before
# Unconfigured{}
```

[読込み試験](../../src/ir/image/tests/process.rs)では、引数と戻り値の型が同じ `wait` を `cancel` に書き換え、呼出し位置と命令の不一致を検出します。[実行試験](../../tests/modules/project_image_files.rs)では、許可した名前と異なる名前の両方について、出力と記録をソース実行と照合します。

### 保存したアプリで子プロセスの起動を確認する

`std:process::session` を取り込むと IR 59・VM 52 以降を使います。[この例](../../tests/process_cli/saved_session.ceru)は、子の標準出力から最初の1行を受け取ってから標準入力を閉じ、終了結果を回収します。

```sh
cerune build ir tests/process_cli/saved_session.ceru --include-sources -o session.ir.json
cerune inspect-image ir session.ir.json
cerune run-image ir session.ir.json
```

`inspect-image` には未使用の関数も含めて `session.start`、`session.wait_line`、`session.close_stdin` が並びます。上の `run-image` では子プロセスの接続設定を省いています。例のプログラムは起動を2回試みるので、`Unconfigured{}` を2行表示します。VM では3行の `ir` を `vm` に替えます。

実際に起動するには[子プロセスの許可と設定](#保存したアプリで子プロセスを実行する)を実行ごとに渡します。毎回空の受付一覧から始まり、[通知のバイト数と起動時間の上限](async-io.ja.md#子プロセスの起動を最初の1行で確認する)はソース実行と同じです。

[読込み試験](../../src/ir/image/tests/process.rs)では、同じ `u64` の `line_limit` と `startup_ms` の入替え、呼出し位置や `Notification` のフィールドの改変を検出します。[実行試験](../../tests/modules/project_image_files.rs)では、最初の1行が届く場合と改行前に子が終了する場合の出力と操作記録をソース実行と照合します。

### 保存したプログラムに引数を渡す

[数列を作る例](../../examples/arguments/seed.ceru)を一度保存します。同じ初期値から、出力する個数を変えて実行してみましょう。VM で試すときはコマンドとファイル名の `ir` を `vm` に替えます。

```sh
cerune build ir examples/arguments/seed.ceru --include-sources -o seed.ir.json
cerune run-image ir seed.ir.json -- 1337 3
cerune run-image ir seed.ir.json -- 1337 1
```

最初は `64538327`、`1478294467`、`18110394` を1行ずつ、次は `64538327` だけを表示します。保存ファイルには引数を取得して整数に変換する命令が入ります。引数の値と上限は毎回、起動時に渡します。

- 最初の `--` より後ろは、次の `--` や `--allow-stdin` も含めてプログラムの引数です。引数を省くと `arg_count()` は 0、空文字を1個渡すと 1 を返します。JSON を `--image-stdin` から読むときも同じです。
- `--` の前で `--argument-count-limit` と `--argument-byte-limit` を指定できます。既定は4,096個、UTF-8 で合計1,048,576バイトです。いずれかを超えると最初の命令を実行する前に停止します。添字が負のときや文字列の確保に必要な容量が足りないときは、引数を取得した位置で停止し、直前までの出力が残ります。
- Rust では [`Arguments::capture`](../../src/runtime/arguments.rs) で作った引数と読み込んだプログラムを `ir_executor::run_with_arguments` または `vm::run_with_arguments` に渡します。未接続の場合は最初の参照で停止します。0個で実行するには空のスライスを渡します。

[読込み試験](../../src/ir/image/tests/arguments.rs)では、同梱した標準モジュールの本文と呼出し位置、補助関数へ渡す添字、`Argument::Value` に収めた文字列を検査します。[CLI の試験](../../tests/main_entry/image_pipe.rs)では出力、診断、実行記録をソースから実行した結果と比べます。

### 保存したプログラムに行を渡す

[2行を保持する例](../../examples/stdin/retained_lines.ceru)を一度保存し、POSIX シェルで2回実行します。IR で試すときは各コマンドの `vm` を `ir` に替えます。

```sh
cerune build vm examples/stdin/retained_lines.ceru --include-sources -o lines.vm.json
printf 'sky\nsea' | cerune run-image vm lines.vm.json --allow-stdin
cerune run-image vm lines.vm.json --diagnostic-format runtime-v1
```

1. `--allow-stdin` を指定すると、1行目は LF を含む `["sky\n"]`、2行目は改行のない `["sea"]` と表示されます。
2. 省略すると、最初に行を読もうとした位置で `io-v1` の `code=unconfigured`、`consumed=0` が表示されます。`--image-stdin` は JSON を読むために標準入力を使うので、`--allow-stdin` と併記すると起動前に止まります。

保存するのは命令とソース、各種上限です。実行者が毎回、入力元を指定します。Rust では `ir_executor::run_with_resources` または `run_bytecode_with_resources` に、読み込んだプログラムと[行入力](standard-io.ja.md)に使う `Input` を渡します。

未使用の関数も保存します。必要な形式は `std:io` が IR 36・VM 31 以降、`std:env` と `std:num` が IR 37・VM 32 以降です。関数の数には、標準モジュールの関数とコンパイラが作る補助関数を含めます。

| IR | VM | 保存できる関数の数 |
| --- | --- | ---: |
| 36–42 | 31–36 | 1,024 |
| 43–46, 49, 58 | 37–40, 43, 51 | 2,048 |
| 47–48, 50–54, 56–57, 59 | 41–42, 44–50, 52 | 4,096 |
| 60–76 | 53–69 | 8,192 |

[読込み試験](../../src/ir/image/tests/input.rs)は同梱モジュールの版・本文、読取り命令の位置、上限を渡す引数と戻り値を検査します。[実行試験](../../tests/main_entry/image_pipe.rs)は空行、EOF、CRLF、NUL、不正な UTF-8、上限超過で、出力・停止位置・消費バイト数・記録をソース実行と照合します。

### 次の入力を待つ前に返信する

`flush();` を含むプログラムを IR 45・VM 39 以降で保存します。`print` で書いた内容をその場で送り、相手が返信を受け取ってから次の行を送れるようにします。

```sh
cerune build vm examples/io_protocol/explicit_flush.ceru --include-sources -o prompt.vm.json
cerune run-image vm prompt.vm.json
```

[この例](../../examples/io_protocol/explicit_flush.ceru)は関数で1回、ループで2回、最後の文字列の直後に1回、計4回出力を送ります。保存ファイルには命令の位置とノード番号が残ります。[送信に失敗した場合](../../src/ir/image/tests/flush.rs)は、その `flush();` の位置で停止します。実行器は書込み済みのバイトを再送せず、後続の処理を止めます。

[stelle](https://github.com/Cerune-Lang/stelle/blob/bcf0c22857e813acf9f5dfbb4fc96d189a3ffca3/src/browser_bridge.ceru) は最初の入力を読む前に初期画面を送り、[Tocori](https://github.com/Cerune-Lang/Tocori/blob/f18dad38c112807717ef7dbdd7d04f7c404e9d23/src/mascot.ceru) は操作ごとにマスコットの状態を返します。[パイプの試験](../../tests/stdin_routes.rs)では、相手が入力を閉じる前に返信が届くことを確かめます。

### 型と配列長をどこで決めたか調べる

[型推論の例](../../examples/generic_inference.ceru)で、`packet` の型は `[u8; 3]` です。次の二つの呼出しは、保存した関数を共有します。

| 呼出し | `T = u8` と `N = 3` の根拠 |
| --- | --- |
| `count(packet)` | 型と長さの両方が `packet` の位置を指す |
| `count::<u8, 3>(packet)` | 型は `u8`、長さは `3` の位置を指す |

IR 25・VM 20 以降は、具体化した型や関数ごとに、宣言位置、型の条件、決定した引数と各使用箇所を `generic_origins` に記録します。IR では各宣言の `generic_origin`、VM では読み込み結果の `generic_origin(具体化後の名前)` で参照できます。VM の命令と表を一緒に調べるときは `program()` を使います。`into_program()` は命令や変数の情報を取り出すときに、この表を手放します。

読込み時には[宣言名、型の条件、引数の個数、ファイル番号、UTF-8 の開始・終了位置を検査](../../src/ir/image/tests/generics.rs)します。実行には保存した命令を使います。記録されたソースがその命令の生成元であることを確認するには、信頼できるソースから作り直して照合してください。

### 配列の長さを決めた定数を調べる

[型と長さの例](../../examples/generic_functions.ceru)では、`const PAIR: u8 = 2;` が `[string; PAIR]` の長さを決めます。後半の `first::<Label, 2>` は二つのラベルを受け取ります。先頭のラベルから読み取った値は `保存` と `true` です。

| 調べたいこと | 確認方法 |
| --- | --- |
| 定数の宣言、初期値の式、確定した値 | IR は `program().constant_definitions`、VM は読込み結果の `constants()` を参照します。位置を調べる間は VM の読込み結果を手元に残します。 |
| 配列の型に書いた `PAIR` の位置 | `array_length_uses` の各位置を `sources().slice(span)` に渡します。[プロジェクトの試験](../../tests/modules/project_images.rs)では、アプリ側から import 先の定数までたどります。 |
| レコードを並べた配列の大きさ | 座標を二つ持つ点は1点で2要素です。1行64点を32行並べると上限の4,096要素に達します。[読込み試験](../../src/ir/image/tests/static_data.rs)は、呼ばれない関数の引数でもこの上限を確かめます。 [Lean で数え方を検証](../../experiments/lean/ImageFields.lean)しています。 |

たとえば、次のプログラムでは `BASE` を後ろで宣言しています。

```cerune
const COUNT: u64 = BASE + 1u64;
const BASE: u64 = 1;
values: [i64; COUNT] = [7, 8];
print(values[1]);
```

Rust API で `COUNT` の `initializer` を見ると、加算と `BASE` の参照先が分かります。`value` は計算済みの `2` です。保存した JSON では、初期値が整数一つなら `initializer`、演算や定数参照を含むなら `expression` に入ります。各式には元のノード番号とソース位置が残ります。VM は保存した命令に埋め込まれた値を使い、`8` を表示します。

読込み時には、保存した式を実行器と同じ整数演算で計算し、型・数値・位置を照合します。たとえば `u8(n)` と `convert<u8>(n)` では、元の型で `n` を計算し、結果が 0〜255 に収まることを確かめます。参照先もたどるので、同じ値を持つ定数どうしで参照が循環した場合も[実行前に検出できます](../../src/ir/image/tests/static_data.rs)。この検査に使うのは保存した式です。ソース本文は位置を調べるときに参照します。

[配列の長さの例](../../examples/array_length.ceru)で、`VALUES` は `[2, 4, 6, 8]`、`COUNT` は `array_len(VALUES)` です。コピーの先頭を100にすると、合計は118になり、元の配列は合計20のままです。

コンパイラは初期式を `expression` に、計算した整数の並びを `array_value` に保存します。読込み時に各要素を左から再計算し、値、型、位置、個数を照合します。IR の `array_constant` は使用箇所ごとに配列と各要素のノード番号を持ちます。コピーした各要素の位置には、その箇所の `VALUES` の位置を使います。VM では各要素を積む命令の出自から位置をたどれます。

[列挙値から配列の長さを決める例](../../examples/match_values.ceru)では、`Count::Some` に入れた `2` が条件 `n > 0` を満たし、最初の分岐で長さ `2` が決まります。IR 54・VM 48 から、読込み時に保存した補助関数の番号をたどり、呼出し位置と宣言位置を照合します。タグの判定、条件、戻り値をデータとして読み取り、全分岐を検査した上で、選ばれた値が保存値と一致するか確かめます。

この形の `match` を保存するには、各フィールドに `i64` リテラルを入れた列挙値を直接 `match` に渡します。分岐ごとに名前を付けられるフィールドは一つまでで、残りは `_` で受けます。条件にはそのフィールドと `i64` リテラルの比較を使えます。分岐の結果にはそのフィールドか `i64` リテラルを指定します。`-1` には符号反転の演算が加わるので、ここで扱えるリテラルは 0 以上です。

この例の VM 48 は `print(COUNT)` を、確定した整数を積んで表示する命令に変換します。命令には値とソース位置が残ります。定数の番号はこの命令に含まれないため、読込み時に照合できるのは宣言の初期式と保存値までです。使用箇所の実行結果は、ソースからの実行と読み戻した VM の出力を比較して確かめます。

### 設定値をコピーした後に元の値を確かめる

[計測器の設定例](../../examples/constants.ceru)では、`BASE` から倍率だけを変えて `TUNED` を作ります。配列を取り出して先頭を 99 に書き換えた後も、両方の設定に 10 が残ります。`LABEL` は「定数」と NUL、CR、LF の計9バイトです。

IR 56・VM 49 は初期式を `expression` に、計算済みの値を `frozen` に記録します。整数と1次元の整数配列には従来の `value` と `array_value` を使います。例えば `byte_len(LABEL)` は文字列を読むので新しい形式を選び、結果の 9 を `value` に入れます。

読み込むときは、短絡で飛ばす式も含めて型と参照先を調べ、実際に選ぶ式だけを計算します。`SKIP` では右辺のゼロ除算を飛ばします。計算結果と保存値を照合するときは、レコードの各項目を宣言順に調べ、列挙値ではタグと未使用の欄まで確かめます。

| 調べる場所 | 読込み時に確かめること |
| --- | --- |
| IR の `data_constant` | 宣言番号から値を取り出し、子から親の順に `node_ids` を割り当てます。各要素とフィールドの位置は定数を使った箇所です。 |
| VM の `constant_uses` | 各項目は命令列の末尾、宣言番号、参照式のノード番号です。記録された命令列を末尾から宣言値と照合し、列の途中への分岐を検出します。`if` の条件には参照式の番号が残ります。 |

読込み時に補う型名とフィールド名、参照ごとに複製する文字列・浮動小数点数の表記・型名・フィールド名は合計 8 MiB までです。[定数の検査](../../src/ir/image/tests/data_constants.rs)では宣言値や命令を変えた場合、[コピーの試験](../../src/ir/image/tests/constant_owners.rs)では文字列の保持・解放が欠けた場合を確かめます。

### パケットをコピーして二つの値を更新する

[パケットの例](../../examples/packet_counter.ceru)では、`Packet { ..packet, sequence: packet.sequence + 1, flags: packet.flags | 2 }` が受信済みの値をコピーします。元のフラグは 1、コピーのフラグは 3 です。本文の日本語、NUL、CR、LF はそのまま残ります。

```sh
cerune build vm examples/packet_counter.ceru --include-sources -o packet.vm.json
cerune run-image vm packet.vm.json
```

`records` は型とフィールドを宣言順に並べます。値を作る `construct` は最初にコピー元を評価し、続けて初期値をソースに書いた順に評価します。たとえば宣言が `x, y` で初期値が `y: f(), x: g()` なら、保存後も `f()` が先です。[読込み時の検査](../../src/ir/image/tests/records.rs)は、型の循環、フィールドの重複や不足、型違いを実行前に検出します。

フィールドには数値、真偽値、文字列、固定長配列、ほかの `type` や `enum` の値を使えます。[行列の例](../../examples/matrix_composition.ceru)は二次元配列を格納します。要素数は内側の型と配列を展開して数えます。`type` の文字列フィールドには `concat` の結果も保存できます。文字列リテラルとそのコピーだけで保持や解放の処理が要らない場合は、従来の形式を使います。

### 省略したフィールドはいつ計算するか

[`Reading` の例](../../examples/product_update_order.ceru)で、`label` の既定値は `text("default")` です。`text` は受け取った文字列を表示してから返すため、呼ばれた時点が出力に現れます。

```sh
cerune build vm examples/product_update_order.ceru --include-sources -o reading.vm.json
cerune run-image vm reading.vm.json
```

| 処理 | 出力の先頭4行 |
| --- | --- |
| コピー元を作る `source()` が始まる | `base` |
| `Reading { value: 1 }` で省略した `label` を計算する | `default` |
| コピーに指定した `label` を計算する | `replacement` |
| 続いて `value` を計算する | `2` |

新しい値を作るときは、明示した式を書いた順に計算し、続いて省略した項目を型の宣言順に計算します。`..元の値` で省略した項目はコピー元から引き継ぎます。

IR は型宣言の式と各使用箇所の式にそれぞれの NodeId を保存します。VM は値を作る命令に、既定値を使ったフィールドの番号を記録します。[別ファイルの型を使う試験](../../tests/modules/project_images.rs)では、既定値の計算で止まると型宣言側、明示した式で止まると呼出し側のファイル番号とバイト位置を確認します。

### `match` の条件を調べる順番を確かめる

[条件付きの分岐](../../examples/match_guards.ceru)では、`subject(saved)` が `Value { n: 7 }` を返します。

```sh
cerune build ir examples/match_guards.ceru --include-sources -o guards.ir.json
cerune run-image ir guards.ir.json
```

| 出力 | 実行した処理 |
| --- | --- |
| `対象` | `subject` を一度呼び、判定に使う値を保存 |
| `負数?`、`正数?` | `Empty` の条件を飛ばし、`Value` の条件を上から順に評価 |
| `7`、`Empty{}` | `saved` を変更した後も、取り出した `n` は 7。続けて変更後の `saved` を表示 |
| `false`、`1` | `&&` が右辺の `match` を飛ばし、最後のループが 1 を表示 |

`records` の `variants` は宣言順です。`Value` の番号は 0、`Empty` は 1 です。値を作るときは、番号、選んだフィールドの初期値、残りのフィールドのゼロ値の順に記録します。IR と VM の[読込み試験](../../src/ir/image/tests/variants.rs)は、範囲外の番号、未選択のフィールドに書かれた値、表示する名前や分岐先の誤りを検出します。`match` や表示のために生成した関数は呼出し深さに数えず、読込み時に補助関数だけで呼出しが循環する経路を検査します。

`concat` や `array_copy` を併用すると、コンパイラはメモリの保持と解放を記録するために一時変数を作ります。たとえば `Empty` の番号 1 をいったん変数に入れた場合、読込み時に代入元までたどって 1 と確かめます。VM の分岐が合流した後は、すべての経路で同じ値を確認できたときにその値を使います。

値を持たない選択肢が257個あっても、値の格納に使うのは番号1個です。[保存と読込みの試験](../../src/ir/image/tests/variants.rs)では最後の選択肢の番号 256 を読み戻し、範囲外の 257 を拒否します。選択肢名はソース本文と JSON の容量に含まれます。

たとえば、別々の型を65件宣言し、最後の型の整数を1個読む場合、値の大きさは1要素です。一方、1つの型に整数のフィールドを65個持たせると、値の大きさは65要素です。[形式を選ぶ試験](../../src/ir/image/tests/records.rs)では、どちらも IR 22・VM 17 で保存し、宣言数とフィールド数がともに64以下の同じ例は従来の IR 21・VM 16 で保存します。

### 保存した気温の記録を更新する

[気温の例](../../experiments/images/readings.ceru)は、8時の記録をコピーしてから、元の配列に12時の記録を追加し、8時の気温を訂正します。更新後の配列には15度と19度、朝に取ったコピーには14度が残ります。両方の `vm` を `ir` に替えると IR でも試せます。

```sh
cerune build vm experiments/images/readings.ceru --array-heap-limit 48 --include-sources -o readings.vm.json
cerune run-image vm readings.vm.json --diagnostic-format runtime-v1
```

`Reading` の時刻と気温はどちらも `i64` です。配列の使用量は1件につき16バイトで、更新用の2件とコピーの1件で48バイトになります。

| 配列の上限 | 最後に確認できる動作 |
| --- | --- |
| 15バイト | 最初の `array_copy` で停止 |
| 31バイト | 朝の記録を `morning` にコピーする位置で停止 |
| 47バイト | `14` を表示した後、`array_reserve` で停止 |
| 48バイト | 追加が成功し、更新後の配列と朝のコピーを表示 |

[CLI の試験](../../tests/main_entry/images.rs)は、停止する式の NodeId と Span、そこまでの出力、実行記録をソース実行と照合します。読込み時には型宣言から1件分のバイト数を計算し、VM の予約命令に記録された値も照合します。

### 予報を更新した後も朝の空を読む

[天気予報の例](../../experiments/images/forecast.ceru)では、`today` を `morning` にコピーしてから、今日の予報を「青空」から「夕焼け」に更新します。実行すると、更新前の「青空」、更新後の「夕焼け」、朝に保存した「青空」の順に表示されます。

```sh
cerune build ir experiments/images/forecast.ceru --string-heap-limit 15 --array-heap-limit 32 --include-sources -o forecast.ir.json
cerune run-image ir forecast.ir.json --diagnostic-format runtime-v1
```

| 上限を変えて試す | どこで止まるか |
| --- | --- |
| 文字列を14バイトにする | 「青空」を一度表示して、`concat("夕", "焼け")` で停止。「青空」の6バイトと「夕焼け」の9バイトが同時に必要。 |
| 配列を31バイトにする | 表示前の `morning: = today;` で停止。文字列の内容を共有する間も、配列はそれぞれ16バイトを使う。 |

IR と VM の読込み時には、型宣言から保持が必要なフィールドを列挙します。保持の命令は宣言順に各フィールドを一度ずつ訪れ、解放の命令は逆順にたどります。[読込み試験](../../src/ir/image/tests/records.rs)は、同じ型のフィールドの取り違え、解放漏れ、親を解放した後の読取りを検出します。

### 気温の記録をコピーすると、配列に何バイト必要か

[気温の例](../../experiments/images/series.ceru)では、`Series { ..today, hour: 9 }` で時刻を変え、気温の配列を `morning` にコピーします。`today` を更新した後も、`morning.readings[1]` は 14 です。

```sh
cerune build vm experiments/images/series.ceru --array-heap-limit 48 --include-sources -o series.vm.json
cerune run-image vm series.vm.json --diagnostic-format runtime-v1
```

`i64` が2個入った配列は16バイトです。更新が終わるまで、元の配列、朝のコピー、更新用の配列を同時に使います。

| 配列用の上限 | 表示される順番 | 実行結果 |
| --- | --- | --- |
| 31バイト | 出力前に停止 | 朝のコピーを作るときに上限を超える |
| 47バイト | 9、14 | `array_copy([17, 19])` で上限を超える |
| 48バイト | 9、14、19、14 | 更新後も朝の値を読める |

`[[i64]; 2]` のように外側だけが固定長の場合、レコード内には2行分の参照を置き、各行の内容は実行時に確保します。[Lean の計算例](../../experiments/lean/ImageFields.lean)で参照の個数を検証しています。この型の作成と読取りまでを保存できます。

### 標準モジュールの型をたどる

[1バイトに収まる整数を選ぶ例](../../experiments/images/optional_byte.ceru)は `std:option` を読み込みます。0 と 255 は `Some` の中の値を表示し、256 は `None` に対応する `-1` を表示します。両方の `ir` を `vm` に替えると VM でも試せます。

```sh
cerune build ir experiments/images/optional_byte.ceru --include-sources -o byte.ir.json
cerune run-image ir byte.ir.json
```

この例では、`Option<u8>` を使う式はファイル1、`Option<T>` の宣言はファイル2にあります。`imports` には `id`、`name`（`std:option`）、`standard_version`（1）、`text`（本文）が入ります。[複数のファイルから違う別名で読み込む例](../../tests/modules/project_images.rs)でも、同じ標準モジュールは1件として数えます。

[読み込み処理](../../src/ir/image/sources.rs)は、保存した各標準モジュールの名前・版・本文を[コンパイラに同梱したソース](../../src/modules.rs)と照合します。三つがそろって一致すると、そのソースを標準モジュールとして扱います。[コンパイラを更新したとき](#保存したファイルを更新後のコンパイラで試す)も同じ照合を行います。

`build ir` と `build vm` はファイルまたは `--source-stdin` から一つのソースを読み、同梱の標準モジュールを解決します。保存時は呼び出さない関数も検査します。

[相対パスで読み込む例](../../examples/modules/main.ceru)を保存するには、1行目の `import` を残し、`mut readings` から最後までを `fn main() -> void` に入れます。入口をアプリとして登録し、[気温変換の例](#保存したアプリの停止位置をたどる)と同じように `project build` で読取りを許可するディレクトリを指定します。登録前のスクリプトをそのまま保存する方法は [#737](https://github.com/Cerune-Lang/Cerune/issues/737) で検討中です。

[NUL を探す例](../../experiments/images/byte_search.ceru)を保存してみましょう。`std:bytes` の関数もファイルに入ります。

```sh
cerune build ir experiments/images/byte_search.ceru --include-sources -o search.ir.json
cerune run-image ir search.ir.json
```

両方の `ir` を `vm` に替えると VM でも試せます。配列のうち `[1..4]` は `[97, 98, 0]` です。先頭の2バイトが一致して `true`、NUL の位置はこの範囲の先頭から数えて `Some{value: 2}` です。終端を1つ縮めた範囲と空の範囲では、どちらも `None{}` を返します。

### 保存したアプリに同じ時刻列を渡す

[合計を求める例](../../examples/project_timing/src/main.ceru)は、計算の前と後で時刻を読みます。次のコマンドを実行すると、IR と VM のどちらも `sum`、`5550`、`77` を順に表示します。ここで 77 は渡した2時点の差です。実際の処理速度を比べるときは `--clock-samples-ns` を省きます。

```sh
cerune project build ir measure --manifest examples/project_timing/Cerune.toml --allow-read examples/project_timing --include-sources -o measure.ir.json
cerune project build vm measure --manifest examples/project_timing/Cerune.toml --allow-read examples/project_timing --include-sources -o measure.vm.json
cerune run-image ir measure.ir.json --clock-samples-ns 0,77 -- elapsed
cerune run-image vm measure.vm.json --clock-samples-ns 0,77 -- elapsed
cerune run-image vm measure.vm.json --clock-samples-ns 0 --diagnostic-format runtime-v1
```

最後の実行では、`sum` を出力してから、[16行目の2回目の読取り](../../examples/project_timing/src/main.ceru#L16)で `clock-samples-exhausted` と表示して止まります。保存時と読込み時の検査では時刻列を消費せず、実行中に到達した読取りごとに1個使います。

IR 57・VM 50 は `std:time` の関数と呼出し位置を保存します。時刻列は実行ごとに渡します。実時計を使うと最初の読取りが 0 になり、以降はそこからの経過ナノ秒を返します。`operations()` は未使用の関数も含めて `time.monotonic_ns` を表示し、実行記録の `clock` には実際に読んだ位置と結果が残ります。

### 配列の一部を関数で読む

[範囲を二度選ぶ例](../../experiments/images/borrowed_slice.ceru)では、`[10, 20, 30, 40]` の `[1..4]` を `second` に渡します。関数内での先頭は `20` です。そこから `[1..2]` を `first` に渡すと、元の配列の添字 2 にある `30` を読みます。終了位置の一つ手前までが読める範囲です。

```sh
cerune build ir experiments/images/borrowed_slice.ceru --include-sources -o window.ir.json
cerune run-image ir window.ir.json
```

両方の `ir` を `vm` に替えると VM でも試せます。後半では、動的配列から `array_copy` で保存した `[20, 30]` と、呼出し後に書き換えた元の配列 `[10, 99, 30, 40]` を表示します。

IR は引数の `borrow` の位置を、VM は借用する引数の番号を保持します。どちらも元の配列と、開始・終了位置の組を関数に渡します。[読込み時の検査](../../src/ir/image/tests/slices.rs)では、固定長配列の長さ、借用する引数と範囲の対応、添字を調べる命令と引数の順序を確認します。

| 呼出しを変えて試す例 | 停止する場所と理由 |
|---|---|
| `first(borrow fixed[1..1])` | 空の範囲を渡せる。関数内の `values[0]` で `array-index-out-of-bounds` |
| `first(borrow fixed[1..5])` | 終了位置が要素数 4 を超える。呼出し側で `array-range-out-of-bounds` |

### 保存したアプリの停止位置をたどる

[気温変換の例](../../examples/project_dependencies/Cerune.toml)では、アプリ `report` が依存先の関数を呼び出して、摂氏20度を華氏に換算します。リポジトリのルートで次のコマンドを実行すると、保存した VM 命令が `68` を出力します。両方の `vm` を `ir` に替えると IR から試せます。

```sh
cerune project build vm report --manifest examples/project_dependencies/Cerune.toml --allow-read examples/project_dependencies --include-sources -o report.vm.json
cerune run-image vm report.vm.json
```

| SourceId | 保存する相対名 | 呼び出す関数 |
| --- | --- | --- |
| 1 | `src/main.ceru` | `main` |
| 2 | `packages/temperature/src/degrees.ceru` | `fahrenheit` |
| 3 | `packages/temperature/src/scale.ceru` | `to_fahrenheit` |

`--allow-read` で指定したディレクトリで、`project run` と同じ手順でアプリを読み込みます。**保存先には依存先を含めて、このアプリが読み込んだ全ソースの本文が入ります。** この例の入口の番号は 1、`imports` の各項目には登録順に 2 からの番号、相対名または標準モジュール名、本文を記録します。ファイルの読取り許可はビルド時にだけ使います。

たとえば診断に `file=3` があれば、`bytes` の範囲を3番の本文で探します。読込み時に、関数の宣言、引数、本文の各位置が同じファイルを指し、UTF-8 の文字の途中で切れていないことを確認します。[停止例の試験](../../tests/modules/project_images.rs)では元のプロジェクトを削除し、先に出た文字、桁あふれの理由、式の番号と位置、実行記録を照合します。

### Rust から同じファイルを使う

複数ファイルのときは `save_ir_with_sources` または `save_vm_with_sources` に HIR、対象アプリの `&Compilation.sources`、呼出し深さを渡します。渡した全ファイルが入るため、[この例](../../src/ir/image/tests/sources.rs)のように対象のアプリだけを読み込んで使います。

`cerune_lang::ir::image` の `save_ir` と `save_vm` は HIR、ソース、呼出し深さから JSON のバイト列を返します。`load_ir` と `load_vm` は `Read` を受け取り、検査済みのプログラムを返します。[CLI と API の相互読込み試験](../../tests/main_entry/images.rs)で同じ入力から同じバイト列になることを確認できます。

```rust
let file = std::fs::File::open("sum.vm.json").unwrap();
let image = cerune_lang::ir::image::load_vm(file).unwrap();
let output = cerune_lang::vm::run_with_call_limit(image.program(), image.call_depth_limit()).unwrap();
assert_eq!(output, "0\n55\n");
```

`sources()` で停止位置の本文を取得できます。CLI と同じ番号でファイルや標準入力の本文を読むには `modules::parse_inline_with_sources(name, text)` を使います。import がないときの番号は 0、標準モジュールを読み込むときは入口が 1 です。読込み後もこの番号を維持します。

### ホストから一つの関数を繰り返し呼ぶ

上で作った `sum.vm.json` の `sum` を一度選ぶと、`main` を通さずに引数を変えて計算できます。

```rust
use cerune_lang::embedding::{HostValue, invoke_function};

let image = cerune_lang::ir::image::load_vm(std::fs::File::open("sum.vm.json").unwrap()).unwrap();
let sum = image.resolve_function("sum").unwrap();
assert_eq!(sum.call_depth_limit(), Some(image.call_depth_limit()));
for (n, expected) in [(0, 0), (10, 55), (11, 66)] {
    let result = invoke_function(&sum, &[HostValue::I64(n)]).unwrap();
    assert_eq!(result.return_value(), Some(&HostValue::I64(expected)));
    assert!(result.output().is_empty());
}
```

IR ファイルの場合は `load_ir` で読み、`image.resolve_function("sum", cerune_lang::embedding::IrRoute::Hir)` で選びます。MIR・SSA と各変換も指定できます。ホストが最初に呼んだ関数が深さ1です。

[試験](../../src/ir/image/tests/machine.rs)では上限を4にして、関数を順に5個呼びます。最初の4個が表示した内容は `error.output()`、5個目の呼出し位置と履歴は `error.call_failure()` で読めます。ホストから直接呼び出した最初の関数には、呼出し元のソース位置がありません。`into_program()` で命令だけを取り出すと、上限とソース表の管理はホストが引き受けます。

### 文字列を含むプログラムを保存する

[ラベルの例](../../experiments/images/label.ceru)では、関数が返した文字列を `saved` にコピーしてから、元の変数に空文字列を代入します。

```sh
cerune build ir experiments/images/label.ceru --include-sources -o label.ir.json
cerune run-image ir label.ir.json
```

`saved` には桜、NUL、CR、LF の計6バイトが残ります。添字1の値は161です。結合文字で書いた最後の文字列は、見た目が同じでもバイト列が異なるので比較結果は `false` です。VM でも両コマンドの `ir` を `vm` に替えて試せます。

```text
saved[1]  →  バイトを取り出す  →  u8 に変換する
              元の命令番号          元の命令番号
              └──── 同じソース範囲 ────┘
```

[読込み試験](../../src/ir/image/tests/strings.rs)では変換への直接ジャンプや、2命令の位置の食い違いを検出します。リテラルの本文は保存ファイルのサイズに含まれます。実行中に作る文字列の容量上限が0でも読めます。Rust から関数を直接呼ぶ `HostValue` の引数と戻り値には、引き続き数値と真偽値を使います。

### 文字列を連結してから元の変数に再代入する

[連結の例](../../experiments/images/joined.ceru)では、`word` の値を `saved` にコピーしてから `word` の末尾に `!` を付けます。出力は順に `Cerune` と `Cerune!` です。

```sh
cerune build vm experiments/images/joined.ceru --include-sources --string-heap-limit 13 -o joined.vm.json
cerune run-image vm joined.vm.json --diagnostic-format runtime-v1
```

コピーした直後は両方の変数が同じ6バイトを保持します。再代入の右辺で新たに7バイトを作るので、同時に必要な容量は13バイトです。上限を12にして新しいファイルを作ると、実行時に2番目の `concat` で `allocation-limit-exceeded` と診断されます。IR でも両コマンドの `vm` を `ir` に替えて試せます。

IR 形式13・VM 形式8では、読取りのための一時変数、コピーを保持する `retain`、使い終えた値の `release`、関数へ渡す値を記録します。読込み時には分岐・ループ・関数の出口をたどり、[保持の抜け、二重解放、解放後の参照](../../src/ir/image/tests/owned.rs)を検出します。文字列の管理用に生成した補助関数は呼出し深さに数えません。

`concat("a", "b")[0]` では、バイトを取り出してから `u8` に変換するまでの間に一時文字列を解放できます。変換前の値を読めるのは同じソース範囲の変換命令だけです。

### 配列に入れた文字列をコピーする

[空の色の例](../../experiments/images/labels.ceru)で `labels` を `saved` にコピーし、`labels[1]` を更新します。

| 操作 | `labels` | `saved` |
| --- | --- | --- |
| コピー直後 | 青空、雲 | 青空、雲 |
| 更新後 | 青空、青空! | 青空、雲 |

`print(saved[1])` は「雲」、`print(labels[1])` は「青空!」を表示します。実行時に作る文字列は「青空」の6バイトと「青空!」の7バイトです。コピーでは同じ文字列を保持するので、合計13バイトで足ります。

[読込み試験](../../src/ir/image/tests/arrays.rs)では、保持するループが先頭から、解放するループが末尾から全要素を一度ずつ訪れることを確かめます。要素を置き換えるときは、範囲を検査した添字で以前の値を解放し、同じ位置へ書き込みます。

### 動的配列のコピーに必要な容量を確かめる

[青空の例](../../experiments/images/sky.ceru)は、動的配列 `sky` を `saved` にコピーしてから、`sky[0]` を「雲」に変えます。出力は「青空」「雲」「青空」です。

```sh
cerune build ir experiments/images/sky.ceru --array-heap-limit 32 --include-sources -o sky.ir.json
cerune run-image ir sky.ir.json
cerune build vm experiments/images/sky.ceru --array-heap-limit 31 --include-sources -o sky.vm.json
cerune run-image vm sky.vm.json --diagnostic-format runtime-v1
```

文字列を指す配列の要素は1個16バイトです。元とコピーの2個で32バイトを使い、文字列「青空」の本文6バイトは共有します。上限を31バイトにすると、どちらの経路も `saved` の右辺で `allocation-limit-exceeded` を返します。

読込み時には、確保した個数と初期化ループの回数を照合します。`array_append` では末尾の1個にも書込みが必要です。解放時は最後の所有者が文字列を末尾から順に手放し、続いて配列の領域を返します。[改変したファイルの試験](../../src/ir/image/tests/arrays.rs)で、ループの回数や解放の条件を変えた例を確認できます。

### 満杯の配列にもう一つ追加する

[予約と再試行の例](../../examples/dynamic_arrays/reserve_retry.ceru)では、`values` とコピーの `saved` がそれぞれ1枠を使います。1枠は `i64` 1個分の8バイトです。

| 操作 | `values` | 使用中の枠 | 結果 |
| --- | --- | --- | --- |
| 20 を追加 | `[10]` | 1 / 1 | 満杯なので `false` |
| 合計3枠を予約 | `[10]` | 1 / 3 | コピーの1枠と合わせて32バイト |
| 20 を再度追加 | `[10, 20]` | 2 / 3 | `true`。コピーは `[10]` のまま |

```sh
cerune build vm examples/dynamic_arrays/reserve_retry.ceru --array-heap-limit 32 --include-sources -o retry.vm.json
cerune run-image vm retry.vm.json --diagnostic-format runtime-v1
```

上限を31バイトにして別名で保存すると、最初の `false` を表示した後、8行目の `array_reserve` で `allocation-limit-exceeded` になります。両コマンドの `vm` を `ir` に替えても、同じ式で停止します。

`array_try_push` は追加する値を一度評価してから、残りの枠を調べます。[読込み時の検査](../../src/ir/image/tests/capacity.rs)では、生成された補助関数から呼出し元の可変変数までたどり、空きの確認、枠を開く命令、書込みが同じ配列を指すことを確かめます。

### 32ビットの命令から元の値を取り出す

[命令を組み立てる例](../../experiments/images/instruction.ceru)では、8ビットの命令番号を上位8ビットに、16ビットの値を下位16ビットに入れます。実行すると、組み立てた数値 `16777729`、命令番号 `1`、取り出した値 `513` を順に表示します。

```sh
cerune build vm experiments/images/instruction.ceru --include-sources -o instruction.vm.json
cerune run-image vm instruction.vm.json --trace instruction.trace
```

IR は `u32(opcode)` と `convert<u32>(operand)` の書き方まで保存します。VM はどちらも `convert_integer` 命令にし、変換元と変換先の型、元の式の番号と位置を記録します。`"AB"[0]` のバイト参照では専用の `string_index` が範囲を確認します。[読込み試験](../../src/ir/image/tests/conversions.rs)では、バイト参照の検査を通常の変換に差し替えたファイルを検出します。

VM 26 以降は条件式の番号がある命令だけに `if_condition` を記録します。それ以前の形式で保存すると、番号のない命令には従来どおり `null` が入ります。

### 保存した条件式で右辺を実行するのはいつか

[choose の例](../../experiments/lean/branch.ceru)は `u8` の値を使って `value < 128 && value + 128 < 255` を判定します。`choose(128)` では左辺が `false` なので、桁あふれする `128 + 128` を飛ばし、`else` 側の `128 + 2` で 130 を返します。

```sh
cerune build vm experiments/lean/branch.ceru --include-sources -o choose.vm.json
cerune run-image vm choose.vm.json
```

出力は順に 1、127、129、130、255 です。[全 256 入力の試験](../../src/ir/image/tests/machine.rs)では、254 と 255 のときだけ `else` 側の `value + 2` で停止することも確認します。

IR は左右の式を保存します。VM は分岐に `and_then` または `or_else` と飛び先を記録します。[読込み試験](../../src/ir/image/tests/logical.rs)では、実行時に飛ばす右辺も含めて、型やソース位置の誤り、式の途中へのジャンプを検出します。

### 保存したループで `continue` はどこへ戻るか

[for の例](../../experiments/lean/for_control.ceru)では、`index` が 0 のときに `continue` し、3 のときに `break` します。`advance(0)` は本文で 2 回加算し、最後に `index` の 3 を足して 5 を返します。

```sh
cerune build ir experiments/lean/for_control.ceru --include-sources -o advance.ir.json
cerune run-image ir advance.ir.json --trace advance.jsonl
```

出力は順に 5、6、254、255 です。両コマンドの `ir` を `vm` に替え、出力先に新しいファイル名を指定すると、同じ例を VM で試せます。

| 本文の最後に実行した文 | `for` の次の処理 | `while` の次の処理 |
| --- | --- | --- |
| `continue` | 更新式を先頭から実行して条件を調べる | 条件を先頭から調べる |
| `break` | 最も内側のループを抜ける | 最も内側のループを抜ける |

[更新で停止する例](../../experiments/lean/for_update_failure.ceru)では、入力 0〜254 は `continue` の後に `index + 2` で、255 は本文の `current + 1` で桁あふれになります。[読込み試験](../../src/ir/image/tests/loops.rs)では、内側のループから外側への誤ったジャンプや、更新式から本文中の変数への参照を検出します。本文のどの経路でも `break` や `return` で抜けるときも、VM は更新式の型と参照先を読込み時に検査します。

### 読み書きする形式の選び方

[温度とカウンタの例](../../experiments/images/levels.ceru)を保存すると、`u8` のカウンタが 255 に達し、`f32` の温度が上がったかを表示し、最後に `u64` の最大値を出力します。

```sh
cerune build vm experiments/images/levels.ceru --include-sources -o levels.vm.json
cerune run-image vm levels.vm.json
```

出力は上から `255`、`true`、`18446744073709551615` です。最後の値は整数のまま保存します。JSON を調べる際に倍精度浮動小数点数へ変換すると下位のビットが失われます。

v0.12.0 で書き出せるのは IR 26・VM 21 までです。v0.13.0 は IR 71・VM 64 まで、v0.14.0 開発版は IR 76・VM 69 まで扱います。コンパイラは使用する機能と容量に合う形式を選びます。

| プログラムが使うもの | IR 形式 | VM 形式 |
| --- | --- | --- |
| 従来の計算。例として `i64` の和、`f64` の加算、真偽値による分岐 | 6 | 1 |
| ほかの整数幅、符号なし整数、`f32`、符号の反転、`i64` 以外の数値の `<` のいずれか | 7 | 2 |
| 文字列の型または値 | 8 | 3 |
| 短絡評価を使う式 | 9 | 4 |
| `for`、`break`、`continue` のいずれか | 10 | 5 |
| 減算・乗算・除算、整数の余り・ビット演算・シフト・`wrapping_*`、数値の比較（`<` 以外）、真偽値の否定・比較 | 11 | 6 |
| 固定長配列の型または操作 | 12 | 7 |
| `concat`、一時的な借用、文字列の保持・解放・管理用の補助関数 | 13 | 8 |
| 保存する命令や式に 64〜127 の NodeId がある | 14 | 9 |
| 文字列配列を保持・解放する補助関数を含む | 15 | 10 |
| 動的配列の型または操作 | 16 | 11 |
| 一次元配列全体を表示する関数 | 17 | 12 |
| `array_capacity`、`array_reserve`、`array_try_push` | 18 | 13 |
| 相対 import や `pkg:` で読み込んだ複数のファイル | 19 | 14 |
| 多次元配列の型、行のコピー、複数の添字を使う代入 | 20 | 15 |
| `type` の宣言、値の作成・更新、フィールドの読取り | 21 | 16 |
| `enum` の宣言、条件付き `match`、`type` と `enum` の表示、65件以上の型宣言、65個以上のフィールドを持つ型 | 22 | 17 |
| フィールドの既定値を持つ型の宣言と使用 | 23 | 18 |
| 上の行で選んだ形式に、番号、命令数、JSON のサイズが収まらない。VM では1関数の変数が64個を超える場合も該当 | 24 | 19 |
| 型引数や配列長を決めて生成した宣言と、その使用箇所 | 25 | 20 |
| 整数リテラルで初期化した定数、またはレコードの固定長配列 | 26 | 21 |
| 初期値に演算または他の定数の参照を含む整数定数 | 27 | 22 |
| レコードの動的配列、またはレコードの配列全体を `print` で表示する処理 | 28 | 23 |
| 文字列を含むレコードの宣言と、実行時の保持・解放を検査する命令 | 29 | 24 |
| 動的配列をフィールドに持つ型の宣言。入れ子、コピー、更新時に配列を保持する命令にも対応 | 30 | 25 |
| 整数型どうしの変換、またはソースの合計が16 KiBを超えるプログラム | 31 | 26 |
| 同梱の標準モジュールを読み込むプログラム | 32 | 27 |
| 関数へ渡す読み取り専用スライスと範囲検査 | 33 | 28 |
| 関数が65個以上、NodeId が1,024以上、IR の BindingId が256以上、または JSON が128 KiBを超える場合 | 34 | 29 |
| `std:string` の UTF-8 復号、または `enum` の選択肢に応じた文字列の保持・解放 | 35 | 30 |
| `std:io` の行入力命令を含むプログラム | 36 | 31 |
| `std:env` の引数の取得、または `std:num` の10進整数の読取り | 37 | 32 |
| `std:fs` と `std:fs::bytes` の読取り・新規保存 | 38 | 33 |
| 配列・レコード・列挙型の実行時の等値比較 | 39 | 34 |
| IR 36〜39 が 2 MiB を超え、各式と文の項目名を一度だけ書くと収まる場合 | 40 | 命令に応じて31〜34 |
| 列挙型の選択肢が動的配列を直接持つ場合 | 41 | 35 |
| 利用者のソースと標準モジュールがそれぞれ合計 32 KiB 以内で、両方を足すと 32 KiB を超える場合 | 42 | 36 |
| 2 MiB に収めるために変数宣言を短くする場合、または大きな番号が必要な場合 | 43 | 37（関数数またはノード番号が増える場合） |
| `std:process::run` の同期実行 | 44 | 38 |
| `flush();` で出力を送る | 45 | 39 |
| 利用者のソースが合計32 KiB超〜64 KiB、各32 KiB以内 | 46 | 40 |
| 利用者のファイルが2件以上で、1件が32 KiB超または合計64 KiB超 | 47 | 41 |
| `std:process::task` の起動・状態確認・待機・取消・結果取得 | 48 | 42 |
| IR 46 または VM 40 で書いた JSON が 2 MiB を超える場合 | 49 | 43 |
| 合計 32 KiB 超～64 KiB、各 32 KiB 以内で、関数数または番号が IR 46・VM 40 に収まらない場合 | 50 | 44 |
| 標準モジュールだけで合計 32 KiB 超〜64 KiB、1 件 32 KiB 以内 | 51 | 45 |
| 固定長配列のいずれかの次元に65〜128要素、または1次元の整数配列定数 | 52 | 46 |
| 浮動小数点数を含む型変換 | 53 | 47 |
| 列挙値を直接 `match` に渡して整数定数を決める式 | 54 | 48 |
| IR 35 で書いた JSON が 1 MiB を超え、2 MiB 以内に収まる場合 | 55 | 30（上限 1 MiB） |
| 真偽値・文字列・浮動小数点数・レコード・列挙値やそれらの固定長配列を使う定数式 | 56 | 49 |
| `std:time` の経過時間の読取り | 57 | 50 |
| [IR 43 または VM 37 の JSON が 2 MiB を超え、8 MiB 以内に収まる場合](#ir-43-または-vm-37-で-2-mib-を超える場合) | 58 | 51 |
| [`std:process::session` で子プロセスの起動を確認する](#保存したアプリで子プロセスの起動を確認する) | 59 | 52 |
| [4,097関数以上、NodeId が131,072以上、または IR の BindingId が32,768以上](#関数や番号が増えた場合) | 60 | 53（関数数または NodeId） |
| [IR 60 または VM 53 で 8 MiB を超え、配列で書くと 8 MiB 以内に収まる場合](#ir-60-または-vm-53-で-8-mib-を超える場合) | 61 | 54 |
| [実行時に値を選ぶ `if` 式](../../examples/value_selection.ceru) | 62 | 55 |
| [型の一覧にタプルを含むプログラム](#タプルを保存して実行する) | 63 | 56 |
| [定数の初期式に含まれる `if` 式、または固定長配列・レコード・列挙値の `==` や `!=`](#定数の比較と分岐を読み戻す) | 64 | 57 |
| [`const fn` を宣言するプログラム](#関数で計算した表を読み戻す) | 65 | 58 |
| [定数の初期式で `match` が選んだ整数を `const fn` に渡す](#選んだ整数を定数関数に渡す) | 66 | 59 |
| [`const fn` の引数、戻り値または関数内の式で文字列やその固定長配列を使う](#パケット名の配列を読み戻す) | 67 | 60 |
| [`type` で宣言したレコードを `const fn` の引数、戻り値または関数内の式に使う](#気温を記録したパケットを読み戻す) | 68 | 61 |
| [`const fn` が列挙値を扱う場合（レコードや配列に含む場合も該当）](#届いたバイト数から残りを求める) | 69 | 62 |
| [`invoke` の補助関数が関数値をいったん変数に保存する](#関数を値として渡して呼び出す) | 70 | 63 |
| [`attempt` で計算結果や配列の要素を受け取る](#ゼロ除算を受け取って処理を続ける) | 71 | 64 |
| [固定長配列のフィールドを借りる](#固定長配列のフィールドを借りる)（開発版） | 72 | 65 |
| [名前付き積型を借りる](#名前付き積型を借りる)（開発版） | 73 | 66 |
| [`fn id::<u8>` のように型や長さを指定して関数を値にする](#型引数を指定した関数値を保存する)（開発版） | 74 | 67 |
| [借用引数のある関数値、または `T: Record` を指定して具体化した関数や型](#借用引数のある関数値の保存)（開発版） | 75 | 68 |
| [`invoke` の補助関数が、外側の値を取り込まない唯一の候補に引数を直接渡す](#呼び出し先が一つのとき)（開発版） | 76 | 69 |

複数の行に当てはまる場合は、一番下の該当行を使います。同じ `for` でも、更新式が `i = i + 1` なら IR 10・VM 5、`i = i - 1` なら IR 11・VM 6 が必要です。読み込む側にもその形式への対応が必要です。 形式は各ファイルに残る内容で決まります。たとえば、使われないフィールドの既定値だけがレコード配列を含む場合、IR は式を残すため 26、VM は既定値の宣言位置だけを残すため 18 です。

[バブルソート](../../examples/bubble_sort.ceru)では、式と文の番号が69まであるため IR 14・VM 9 を使います。[ロジスティック写像](../../examples/logistic_map.ceru)は127まで使います。変換中に一部の番号が抜けても、保存時には元の番号を残します。通常実行と保存後の診断で、同じ式を同じ番号から探せます。

### 大きな IR を保存する仕組み

IR 36〜39 の JSON が 2 MiB を超えるときに限り、IR 40 でもう一度保存を試みます。形式40では `"node_fields":"id,file,start,end,op"` を冒頭に一度記し、各式と文にはこの順に5個の値を並べます。上限は引き続き 2 MiB です。

たとえば、ソースの先頭が `print(7);` の場合、数値の `7` は次のように読めます。

| 形式 | 数値の記録例 |
| --- | --- |
| 項目名を毎回書く | `{"id":1,"file":0,"start":6,"end":7,"op":{"i64":7}}` |
| 項目名を冒頭に書く | `[1,0,6,7,{"i64":7}]` |

どちらも式の番号は1、ファイル番号は0、UTF-8 の開始位置は6、終了位置は7です。終了位置の直前までが式に当たります。読込み時に[項目の数、形式、番号の重複、ソース上の位置](../../src/ir/image/tests/compact.rs)を検査します。保存時には復元した命令と位置を元のプログラムと照合します。

[Symnexa の `apply`](https://github.com/Cerune-Lang/Symnexa/blob/671a23c7cce8fbde841a1343f18150cc5bb68fa4/examples/pc32/apply.ceru)では、IR が 2,556,078 バイトから 1,955,583 バイトに収まりました。保存した IR の実行には形式40を読める版を使います。`build vm` も最初に同じ IR を検査し、この例では従来の VM 34 で 2,007,758 バイトを書き出します。

### 列挙値の中の配列をコピーする

[packet.ceru](../../experiments/images/packet.ceru) を試します。`Packet::Data` はバイト列を持ち、`Packet::Missing` はデータが届いていないことを表します。`saved` に値をコピーしてから `current` に `Missing` を代入すると、関数 `first` は `current` に対して 0、`saved` に対して元の先頭バイト 6 を返します。

```sh
cerune build ir experiments/images/packet.ceru --include-sources -o packet.ir.json
cerune build vm experiments/images/packet.ceru --include-sources -o packet.vm.json
cerune run-image ir packet.ir.json --trace packet.ir.jsonl
cerune run-image vm packet.vm.json --trace packet.vm.jsonl
```

読み手は `Missing` を作る命令で、使わないバイト列の長さが 0 になることを確かめます。コピーでは全選択肢について元の値のタグを調べ、該当する項目だけに新しい配列を渡します。コピー先を読めるのは、該当する分岐で値を書き終えた後です。[読込み試験](../../src/ir/image/tests/enum_arrays.rs)では、長さを 1 に変えたファイルや、書込みを飛び越える命令を含むファイルが実行前に拒否されることを確かめます。

[packets.ceru](../../experiments/images/packets.ceru) では `Data` と `Missing` を動的配列に入れてコピーし、元の先頭要素を `Missing` に置き換えます。コピー先には先頭バイトの 6 が残ります。

```text
[Data{bytes: [6]}, Missing{}]
[Missing{}, Missing{}]
```

配列を作るループの中で、各要素の種類に応じて必要なバイト列だけをコピーします。読込み時には、すべての選択肢が同じ一時変数に書き込み、その後で要素が完成する順序を確かめます。作成途中の配列をコピー元にしたファイルや、書込みを飛び越える命令を含むファイルは実行前に拒否します。

[CLI の試験](../../tests/main_entry/images.rs)では元の配列とコピー先が同時に存在する時点を調べます。それぞれに 24 バイトの要素が 2 個と 8 バイトの格納領域を使う `u8` が 1 個あり、合計は 112 バイトです。`--array-heap-limit 112` で上の 2 行が表示され、111 では `saved: = rows;` の `rows` で停止します。

IR 41 は形式40と同じ順で式と文を記録します。VM 35 は冒頭の `instruction_fields` で命令の項目順を示します。各行は `[[ノード番号, ファイル番号, 開始バイト, 終了バイト], 条件式の番号, 命令]` です。出自や条件式がない欄は `null` です。Sashimi の `object-pair` を保存すると、IR は 2,034,285 バイト、VM は 1,461,887 バイトに収まりました。

### 長さの異なる行をまとめてコピーする

[rows.ceru](../../experiments/images/rows.ceru) を試します。`[[i64]; 2]` は行数が2に決まり、各行の長さを実行時に選べます。`saved: = rows;` は行を順にコピーします。元の配列に 9 を書いた後も、`saved` の先頭には 2 が残ります。

```sh
cerune build ir experiments/images/rows.ceru --include-sources --array-heap-limit 32 -o rows.ir.json
cerune build vm experiments/images/rows.ceru --include-sources --array-heap-limit 32 -o rows.vm.json
cerune run-image ir rows.ir.json --trace rows.ir.jsonl
cerune run-image vm rows.vm.json --trace rows.vm.jsonl
```

| 配列に使えるバイト数 | 実行結果 |
| --- | --- |
| 32 | 元の2行とコピー先の2行が各8バイトを使い、`[[2], [3]]`、`[[2], [3]]`、`[[9], [3]]` の順に表示します。 |
| 31 | 最初の `[[2], [3]]` を表示した後、コピー先の2行目を確保する際に `saved: = rows;` の右辺で `allocation-limit-exceeded` が発生します。 |

この例は IR 20・VM 15 の命令で表せます。読込み時には、各行を先頭から末尾まで新しい配列にコピーし、同じ行番号に書き込んでから次の行に進むことを確認します。[読込みと実行の試験](../../src/ir/image/tests/nested.rs)では、コピー途中の行を読む命令や添字のずれを検出します。実行時には保存前後の出力と停止位置を比べ、IR と VM の解放回数も確認します。

レコードでは、対象の配列を最初に読む場合と、同じレコードの数値などを続けて読んだ直後に扱えます。先に文字列を保持したり、ほかの行をコピーしたりする例は、現在の検査では保存時に止まります。

### 標準モジュールを含めて32 KiBを超える場合

たとえば [Symnexa の `pair`](https://github.com/Cerune-Lang/Symnexa/blob/671a23c7cce8fbde841a1343f18150cc5bb68fa4/examples/pc32/pair.ceru) は、アプリとライブラリが20,413バイト、標準モジュールが12,435バイトです。合計は従来の上限を80バイト超えます。この例ではコンパイラが IR 42・VM 36 を選びます。

| 何を数えるか | UTF-8 の上限 | 読み込むときの検査 |
| --- | ---: | --- |
| 入口、相対パスの参照先、パッケージの本文 | IR 42〜45・58 と VM 36〜39・51 で合計32 KiB、IR 46・49・50 と VM 40・43・44 で合計64 KiB、IR 47〜48・51〜54・56〜57・59〜76 と VM 41〜42・45〜50・52〜69 で合計192 KiB | ファイル番号、相対名、式の開始位置と終了位置 |
| 同梱の標準モジュールの本文 | 1 件 32 KiB。合計は IR 42〜50・58 と VM 36〜44・51 で 32 KiB、IR 51〜54・56〜57・59〜76 と VM 45〜50・52〜69 で 64 KiB | 識別名、版、本文をコンパイラに同梱したものと照合 |

同じモジュールを複数の名前で使っても、ソースの一覧に載る本文は1件です。IR 42 の `node_fields` は `id,file,start,end,op;read=id,name,ty` です。変数の読取りを `{"read":[0,"sea","i64"]}` のように書き、番号、名前、型を宣言と照合します。VM 36 の命令の並びは VM 35 と同じです。

改行が LF の `pair` は IR で1,991,459バイト、VM で1,513,072バイトでした。[読込み試験](../../src/ir/image/tests/sources.rs)では上限ちょうどと1バイト超過、本文や項目順が変わったときの拒否を確認します。

### 標準モジュールだけで 32 KiB を超える場合

[Repolarium の画面](https://github.com/Cerune-Lang/Repolarium)で使う標準モジュールは、更新後の `std:string` を含めて 33,196 バイトでした。標準モジュールだけで 32 KiB（32,768 バイト）を 428 バイト超えるため、コンパイラは IR 51・VM 45 を選びます。合計がちょうど 32 KiB なら、従来どおり使った機能や利用者のソースの大きさから形式を選びます。

IR 51（`IR_WIDE_BUNDLE`）・VM 45（`VM_WIDE_BUNDLE`）は標準モジュールの合計が 32 KiB を超え、64 KiB 以内のときだけ使います。利用者のファイルは 1 件だけなら 32 KiB、2 件以上なら 1 件 64 KiB、合計 192 KiB までです。関数の総数、[番号](#同じ表示を65回書くとどの形式になるか)、命令数、JSON の上限は IR 47・VM 41 と同じです。ファイル操作や子プロセスには、実行時に指定した許可が必要です。

### 固定長配列の長さで形式を選ぶ

例えば `[[i64;128];32]` は128個の整数を32行に並べます。1行に65個以上の要素があるため、コンパイラは IR 52・VM 46 を選びます。整数の配列定数を宣言した場合は1要素でも同じ形式です。標準モジュールが合計32 KiBを超える場合や `std:process::task` を使う場合にも、この形式で保存します。

### 小数を読み、変換方法を確かめる

[小数の読取り例](../../examples/float_parsing/values.ceru)は、文字列 `"16777217"` を最も近い `f32` に丸めて 16777216 を返します。同じ数字を整数から `convert<f32>(16777217)` で変換すると、値を保てないため `conversion-inexact` で停止します。

コンパイラは、浮動小数点数を含む型変換が一つでもあれば、IR 53・VM 47 以降を使います。変換前後の型と `mode`（値を保つ `exact`、切捨ての `trunc` など）を記録し、IR には元の表記も残します。丸めを選べるのは浮動小数点数から整数への変換です。[読込みと実行の試験](../../src/ir/image/tests/conversions.rs)では、型や丸めの変更、停止した式の位置、そこまでの出力を調べます。

[配列の試験](../../src/ir/image/tests/fixed.rs)では、連続する固定長の次元を掛けた値が4,096に収まることを確かめます。上の例を33行にすると4,224個になり、保存時に止まります。レコードの配列では各フィールドの分も数えます。読込み時は、未使用の関数の引数や動的配列の中の固定長の行も調べ、必要な形式と記録された番号を照合します。

[保存・読込み試験](../../src/ir/image/tests/bundled_sources.rs)では、`std:process::task` を含む場合と含まない場合に、色の計算結果がどちらも `42` になることを確かめます。読込み時には、保存形式の番号と標準モジュールの合計が合うかを調べ、各モジュールの名前、版、本文をコンパイラに同梱したものと照合します。

### 機械語から元の式をたどるアプリを保存する

[Symnexa の `origins`](https://github.com/Cerune-Lang/Symnexa/blob/671a23c7cce8fbde841a1343f18150cc5bb68fa4/examples/pc32/origins.ceru) は、Object 内の名前を読み、機械語の位置とソースや MIR の命令を対応付けます。補助関数を含む1,141関数を保存し、読み戻しても同じ位置をたどれるように、関数・変数・ノードの番号を保ちます。

IR 43 は IR 42 の `node_fields` に `;bind=id,name,ty,borrowed,mutable,value` を加えます。各宣言には変数番号、名前、型、借用の有無、再代入の可否、初期値の式をこの順に書きます。例えば `mut sea:=3;` では借用が `false`、再代入が `true` です。宣言1件あたり、借用があれば62バイト、それ以外なら45バイト短くなり、冒頭の項目名に39バイト使います。

| LF の `origins` | バイト数 |
| --- | ---: |
| 従来の書き方で必要な IR の容量 | 2,442,348 |
| 7,127件の宣言を順に並べた IR 43 | 2,077,370 |
| 同じアプリの VM 37 | 1,859,274 |

まず使った機能とソースの大きさから保存形式を選びます。次に、標準モジュールとコンパイラの補助関数を含む関数の総数、式や文の番号（NodeId）、変数の番号（BindingId）を調べます。

| 最初に選んだ形式 | IR 43 または VM 37 を使う条件 | IR だけを 43 に切り替える条件 |
| --- | --- | --- |
| [IR 35・VM 30](../../src/ir/image/tests/utf8.rs) | 513関数以上、または NodeId が16,384以上 | BindingId が4,096以上 |
| [IR 36〜42・VM 31〜36](../../src/ir/image/tests/bindings.rs) | 1,025関数以上、または NodeId が32,768以上 | BindingId が8,192以上 |

[UTF-8 の保存試験](../../src/ir/image/tests/utf8.rs)では、文字列を持つ列挙値を表示します。補助関数を含む512関数を IR 35・VM 30、513関数を IR 43・VM 37 で保存し、どちらも `A{x: "sky"}` と表示できます。v0.13.0 は両方の形式を読み込めます。

それぞれの形式で実際に保存する番号を比べます。VM は定数と命令の出自にある NodeId を調べます。変数は関数ごとのスロットに収めるので、IR の BindingId だけが大きい場合は元の VM 形式を使えます。VM 37 の命令順は VM 35 と同じです。

IR 36〜39 の JSON が 2 MiB を超えると、まず各命令の項目名を省き、さらに必要なら IR 43 を試します。

### IR 43 または VM 37 で 2 MiB を超える場合

コンパイラは IR 43 で書いた JSON が 2 MiB を超えたときだけ IR 58 を使います。VM 37 から VM 51 への切替えも同じ条件です。ちょうど 2 MiB なら元の形式で保存できます。

`build vm` は先に IR を保存して読み戻し、検査に通ると VM の JSON の大きさで VM の形式を選びます。改行を LF にそろえて測ったところ、Paletta では IR と VM の両方が 2 MiB を超えました。Symnexa で 2 MiB を超えたのは IR だけです。

| アプリ | IR 形式 | IR のバイト数 | VM 形式 | VM のバイト数 |
| --- | ---: | ---: | ---: | ---: |
| [Paletta `configure`](https://github.com/Cerune-Lang/Paletta/tree/87c9b57603bb1375181454158d67ec067d693c7e) | 58 | 2,431,588 | 51 | 2,158,033 |
| [Symnexa `origins`](https://github.com/Cerune-Lang/Symnexa/tree/1418332b40be7f65f8454fdf4bb66baa6eca8d6b) | 58 | 2,181,587 | 37 | 1,954,040 |

IR 58・VM 51 の読込み時には、ファイルのバイト数を確認した後、読み取った値をコンパイラと同じ書式の JSON に戻して数え直します。ファイルの大きさも、字下げや余分なエスケープを除いた後の大きさも、2 MiB を超え、8 MiB 以内に収まる必要があります。命令とソース位置の対応、ソースの容量、関数の数、各番号の上限はそれぞれ IR 43・VM 37 と同じ規則で検査します。

### 複数ファイルのアプリを保存する

`project build` は入口と依存先の UTF-8 バイト数を数えます。利用者のファイルが1件なら32 KiBまでです。下表は、標準モジュールの合計が32 KiB以内で、[使用する機能](#同じ表示を65回書くとどの形式になるか)がより新しい形式を必要としない場合の目安です。固定長配列は各次元64要素まで、定数は整数の単一値、型変換は整数同士を想定しています。

`std:process::task` を使う場合は IR 48・VM 42、[標準モジュールだけで 32 KiB を超える場合](#標準モジュールだけで-32-kib-を超える場合)は IR 51・VM 45 が必要です。`std:process::session` を取り込むと IR 59・VM 52 以降を使います。[関数や番号が増えた場合](#関数や番号が増えた場合)は、下表のどの容量でも IR 60 や VM 53 が必要になります。

| 利用者のファイルが2件以上あるとき | IR / VM | JSON の上限 |
| --- | --- | ---: |
| 合計32 KiBまで | [使った機能で選ぶ](#標準モジュールを含めて32-kibを超える場合) | IR 58・VM 51 は 8 MiB、ほかは形式に応じて最大 2 MiB |
| 合計32 KiB超〜64 KiB、1件32 KiBまで | 46 / 40 | 2 MiB |
| 上と同じファイルで、保存する JSON が 2 MiB を超える場合 | 49 / 43 | 8 MiB |
| 同じソース容量で、関数数または番号が IR 46・VM 40 の上限を超える場合 | 50 / 44 | 8 MiB |
| 1件が32 KiBを超えるか合計64 KiBを超える場合。1件64 KiB、合計192 KiBまで | 47 / 41 | 8 MiB |

たとえば40 KiBと8 KiBの2件なら IR 47・VM 41 です。24 KiB ずつの 2 件で関数と番号が IR 46・VM 40 に収まれば、まずこの組合せで保存します。IR の JSON だけが 2 MiB を超えたときは IR 49・VM 40 になります。VM の JSON も超えれば VM 43 を使います。

入口のファイル名は UTF-8 で 128 KiB、依存先の名前は各 16 KiB までです。保存時と読込み時に長さを確認します。記録した名前はソース位置の表示に使います。

IR 49 と VM 43 は、IR 46 と VM 40 の命令、ソースの容量、関数数、番号の上限を引き継ぎます。読込み時にはファイルと、読み取った値を再び詰めて書いた JSON の両方が 2 MiB 超〜8 MiB に収まることを確かめます。[保存と読込みの試験](../../src/ir/image/tests/dense.rs)では 2 MiB ちょうどとその次の1バイトを調べ、空白やエスケープ表記で大きくした小さなプログラムも検出します。

関数がいくつできるかは、ソースの長さだけでは決まりません。たとえば Luve では Paletta の JSON 読取りを更新した際、ライブラリの型や配列の処理に伴う補助関数が増えました。各ファイルが 32 KiB 以内で合計が 32 KiB 超～64 KiB の場合、関数数と番号を JSON の容量より先に確認します。2,049～4,096 関数、または NodeId が 65,536～131,071 であれば、該当する経路で IR 50 または VM 44 を使います。定数内の式の番号も数えます。

IR は変数の番号（BindingId）が 16,384～32,767 でも 50 を選びます。VM は関数ごとに変数を格納するので、この場合も 40 または 43 に収まることがあります。[保存・読込み試験](../../src/ir/image/tests/project_ids.rs)では関数と番号の上限前後を照合し、小さい番号しか使わないプログラムの版だけを 50・44 に書き換えたときに読込みが止まることも確かめます。

IR 46〜54・56〜57・59〜76 は変数を読む式を `{"read":3}` のように記録します。番号 3 の宣言から名前と型を復元し、式が型に合うことを検査します。命令ごとのノード番号、ファイル番号、開始・終了位置はそのまま残ります。[読込み試験](../../src/ir/image/tests/sources.rs)では未宣言の番号、異なる版の記法、復元する変数名の合計が2 MiBを超える入力を検出します。VM 40〜63 の命令の並びは VM 39 と同じです。VM 64 は `attempt` のためにコンパイラが加えた分岐を `capture_check` として記録します。

[Luve](https://github.com/Cerune-Lang/Luve/tree/4858a6791583f1689fdff4943eb6ddfe12db34fd) の3本はそれぞれ利用者のファイル7件と標準モジュール7件（12,889バイト）を使います。Windows で `project build` に `--include-sources` を指定したときのバイト数です。

| アプリ | 利用者のソース | IR 46 | VM 40 |
| --- | ---: | ---: | ---: |
| `luve` | 39,395 | 1,935,517 | 2,040,465 |
| `luve-check` | 39,551 | 1,945,112 | 2,050,604 |
| `luve-evidence` | 40,489 | 1,960,920 | 2,066,050 |

`luve-evidence` で読取りのたびに名前と型も記録すると、IR は2,260,870バイトでした。宣言番号で記録すると299,950バイト小さくなります。

[資料を指定して検索できる版](https://github.com/Cerune-Lang/Luve/blob/f9c662ee28f328d812aac283fc0a5cfadf6d2870/README.md)では、3本とも保存する JSON が 2 MiB を超え、IR 49・VM 43 を使いました。[Paletta #19 を取り込んだ版](https://github.com/Cerune-Lang/Luve/blob/4c96835d9c723ef32d5b9dfabc901b767adc54d1/README.md#サーバーを保存して起動を確かめる開発版)の `luve` は、標準モジュールを除くソースが合計 63,555 バイトで、64 KiB に収まります。補助関数を含めて 2,062 関数あり、VM 命令の NodeId は最大 66,294 です。どちらも従来の上限（2,048 関数、NodeId 65,535）を超えるため、開発版は IR 50・VM 44 を選びました。

[Ribuné](https://github.com/Cerune-Lang/Ribune/tree/bedd5d17e3b82f3316b89f14ebe2eabb2c89a052) では、利用者の21ファイルが150,142バイト、標準モジュール5件が10,901バイトでした。生成された関数を含む3,625関数を保存すると、Windows で IR 47 は6,491,278バイト、VM 41 は6,556,408バイトです。読込み時に[補助関数の呼出し](../../src/ir/image/functions.rs)を調べ、呼出し元がなくなった関数を順に取り除きます。最後まで残る関数があれば、呼出しが循環しているため実行前に止まります。

### 関数や番号が増えた場合

[Ribuné の機械語照合アプリ](https://github.com/Cerune-Lang/Ribune/blob/c8c2e358bba7dd1663cd5d3d88dd10c34a413ba8/Cerune.bytes.toml)を保存すると、4,575関数のうち4,374個が補助関数です。IR の NodeId は最大147,390、BindingId は最大37,159です。関数だけでも従来の上限4,096個を超えるため、コンパイラは IR 60・VM 53 を使います。Windows と Docker 上の Ubuntu・Debian で同じソースから保存したところ、IR は8,270,803バイト、VM は8,319,512バイトで、各形式の内容は3環境で一致しました。

保存時は IR と VM ごとに、関数の数と記録する番号から形式を選びます。VM は命令、定数の初期値、定数を読み出す式の NodeId を調べます。たとえば BindingId だけが32,768に達した場合、IR は60を使い、VM は従来の形式で保存できます。

同じ関数数でも、使う型や操作とソースの量によって、従来使えた形式が変わります。保存時と読込み時に次の表を使います。関数数、NodeId、BindingId のいずれかがその行の最大値を超えた場合に IR 60 を選びます。VM 53 の判定には関数数と NodeId を使います。

| 従来の形式の例 | 関数数 | 最大 NodeId | 最大 BindingId（IR） |
| --- | ---: | ---: | ---: |
| IR 34 / VM 29 | 128 | 4,095 | 1,023 |
| IR 43 / VM 37 | 2,048 | 65,535 | 16,383 |
| IR 50 / VM 44 | 4,096 | 131,071 | 32,767 |

[短いソースでの試験](../../src/ir/image/tests/project_ids.rs)では、21個の関数がそれぞれ文字列を作り、整数の変数を100回更新します。生成された補助関数と読み込んだモジュールの関数を含めると合計2,168個です。IR 43・VM 37 の上限2,048個を超えるため、IR 60・VM 53 を使います。

IR 60・VM 53 では最大8,192関数を保存できます。8,193個以上を保存しようとすると、`too many functions` と表示します。JSON は引き続き8 MiBまでで、ソースの容量、関数ごとの命令数や変数の置き場所の上限も従来どおりです。

### 条件式を保存して実行する

[商と余りの例](../../examples/value_selection.ceru)では、容量が正のときだけ `divide` を呼びます。次のように試せます。

```sh
cerune build ir examples/value_selection.ceru --include-sources -o division.ir.json
cerune run-image ir division.ir.json
cerune build vm examples/value_selection.ceru --include-sources -o division.vm.json
cerune run-image vm division.vm.json
```

どちらも `divide`、`3`、`2`、`0`、`17` の順に表示します。容量がゼロのときは、分ける前の `17` がそのまま余ります。

IR 62・VM 55 は `if` 式の分岐を補助関数 `$if_value` に記録し、条件の位置と真偽をたどれるようにします。補助関数の呼出しは深さに含めず、選んだ側で呼ぶ `divide` を1回と数えます。[読込みの試験](../../src/ir/image/tests/selection.rs)で、分岐の位置と補助関数の役割を照合し、古い形式への書換えを検出します。

### タプルを保存して実行する

`pair.ceru` に `print((1, true));` と書き、次のコマンドを実行すると、どちらも `(1, true)` を表示します。

```sh
cerune build ir pair.ceru --include-sources -o pair.ir.json
cerune run-image ir pair.ir.json
cerune build vm pair.ceru --include-sources -o pair.vm.json
cerune run-image vm pair.vm.json
```

この例は型の一覧にタプルがあるため、IR 63・VM 56 を使います。実行時に値を選ぶ `if` 式を加えても同じ形式です。要素の型と順序が同じタプルは一つの型を共有します。この例では、型名は `$tuple_0`、要素名は左から `_0`、`_1` です。読込み時に型の重複、要素の名前と順序、ソース上の位置を検査します。

[保存と再実行の試験](../../src/ir/image/tests/tuples.rs)では、`(a, b): = pair(3);` で `pair` を一度だけ呼び、`a` に 3、`b` に 4 を入れることを確かめます。`(mark(1), 2 / 0, mark(3))` では両経路とも `1` を表示し、`2 / 0` の位置で `division-by-zero` により停止します。

### 定数の比較と分岐を読み戻す

コンパイラは、定数の初期式に `if` 式か複合値の比較が含まれるときに IR 64・VM 57 を使います。次の例では、`T` の比較と `V` の分岐を定数の宣言と一緒に保存します。

```cerune
const T: bool = [1, 2] == [1, 2];
const V: i64 = if T { 3 } else { 1 / 0 };
print(V);
```

[読込み時の検査](../../src/ir/image/constants/evaluate.rs)では、条件と両方の枝の型、ソース位置、参照先を確かめます。保存した演算から `T` を計算し直すと `true` なので、`V` は `3` の枝だけを評価します。保存値との不一致や定数の循環参照は実行前に検出します。実行時は確定した値を使い、`3` を表示します。

`==` と `!=` は、配列なら各要素、レコードなら各フィールドを比べます。列挙値ではまずタグを比べ、一致したときだけ該当する選択肢の項目を比べます。列挙値から整数を選ぶ [`match` 式](#配列の長さを決めた定数を調べる)には、引き続き IR 54・VM 48 の規則を使います。

### 関数で計算した表を読み戻す

コンパイラは、`const fn` で[送信長の表](../../examples/packet_sizes.ceru)を作る例に IR 65・VM 58 を使います。4 回の呼出しとソース位置、計算済みの表、初期式全体の命令数を保存します。関数の宣言には `is_const` が付きます。VM 58 には、整数定数や整数の配列をコピーする命令と定数の対応も残ります。

[各項目の開始位置を計算する例](../../examples/packet_offsets.ceru)では、`packet_offsets` に送信長の配列を渡し、返された 5 個の値と初期式の命令数を保存します。実行時の 2 回の呼出しは、元の表と 2 番目の送信長を変えた表を使います。

[両方の読込み処理](../../src/ir/image/constants/calls.rs)は、評価を飛ばす分岐も含めて、呼出し先、引数の型、依存関係を検査します。次に、定数関数と、条件分岐や配列比較のために生成した関数を集め、初期式を再計算します。配列の書換えには[コンパイル時と同じ上限](constants.ja.md)を適用します。命令数の上限には記録した値を使い、最大 100,000 命令とします。命令数か結果が食い違うと、プログラムの開始前に読込みを終了します。配布元が提供したファイルと同じかどうかは、公開されたハッシュ値でも確認してください。

### 選んだ整数を定数関数に渡す

9 バイトのデータを 4 バイトずつ送るとき、何ブロック必要でしょうか。次の例では、`match` が `Payload::Data` の `bytes` から `9` を取り出し、`blocks` に渡します。4 バイトずつ 2 回送ると 1 バイト残るので、`COUNT` は `3` になります。

```cerune
enum Payload { Data { bytes: i64 }, Empty }

const fn blocks(n: i64) -> i64 {
    return n / 4 + if n % 4 == 0 { 0 } else { 1 };
}
const COUNT: i64 = blocks(match (Payload::Data { bytes: 9 }) {
    Payload::Data { bytes: n } => n,
    Payload::Empty {} => 0,
});
print(COUNT);
```

[列挙値を直接書く形](#配列の長さを決めた定数を調べる)を使い、各分岐では取り出したフィールドか 0 以上の `i64` リテラルを返します。関数は `blocks(match …)` のように `match` の外側で呼びます。

コンパイラはこの初期式を IR 66・VM 59 の `match_expression` に保存します。読込み時に両方の分岐を検査し、選んだ `9` から `blocks(9)` を計算し直します。結果の `3` が保存値と一致するか、初期式全体の命令数が `evaluation_steps` と一致するかを確かめます。

`match` だけで整数定数を決める例は IR 54・VM 48 のままです。先に `match` で定数 `PICK` を決め、次の宣言で `blocks(PICK)` を呼ぶ例は IR 65・VM 58 を使います。

### パケット名の配列を読み戻す

コンパイラは、`const fn` の引数や戻り値に `string` や `[string; 2]` を使うと IR 67・VM 60 を選びます。関数の中だけで文字列を扱う場合も同じです。たとえば `const fn size() -> i64 { return byte_len("東京"); }` は整数を返しますが、関数内で文字列を使います。

[パケット名の例](../../experiments/images/packet_labels.ceru)を IR と VM の両方で保存し、各ファイルから実行してみましょう。

```text
cerune build ir experiments/images/packet_labels.ceru --include-sources -o packet_labels.ir.json
cerune run-image ir packet_labels.ir.json
cerune build vm experiments/images/packet_labels.ceru --include-sources -o packet_labels.vm.json
cerune run-image vm packet_labels.vm.json
```

読み込み時には `packet_labels(KINDS)` を再計算し、`["東京\0気温", "東京\0風"]` の各要素を NUL の後まで照合します。`label_bytes(LABELS)` で求める合計は 13 + 10 = 23 バイトです。値と命令数を確認してから実行を始めます。

どちらも[同じ 5 行を表示します](constants.ja.md#観測所名と観測項目からパケット名を作る)。3 行目の `true` は、実行時に作った配列と定数 `LABELS` が一致したことを示します。続く 2 行では、コピーの「雨」と元の「風」を見比べられます。

### 届いたバイト数から残りを求める

[受信状態の例](../../experiments/images/packet_status.ceru)は、8 バイトを受け取る途中と、全部届いた時の値を保存します。5 バイトで `packet_status(5)` を呼ぶと `Need { bytes: 3 }`、8 バイトなら `Complete {}` です。`missing_bytes` は `match` で残りの長さを取り出します。読み戻すと、定数関数をもう一度実行し、種類を表すタグ、各フィールドの値、配列 `[3, 0]`、初期化式ごとの命令数を照合します。

```sh
cerune build ir experiments/images/packet_status.ceru --include-sources -o packet_status.ir.json
cerune run-image ir packet_status.ir.json
cerune build vm experiments/images/packet_status.ceru --include-sources -o packet_status.vm.json
cerune run-image vm packet_status.vm.json
```

### 気温を記録したパケットを読み戻す

[気温の記録例](../../experiments/images/packet_record.ceru)では、`next_packet` が `Packet` を受け取り、新しい `Packet` を返します。名前 `label` と気温の配列 `readings` をレコードにまとめて受け渡すため、コンパイラは IR 68・VM 61 を選びます。次のコマンドで両方のファイルを作り、それぞれを実行できます。

```text
cerune build ir experiments/images/packet_record.ceru --include-sources -o packet_record.ir.json
cerune run-image ir packet_record.ir.json
cerune build vm experiments/images/packet_record.ceru --include-sources -o packet_record.vm.json
cerune run-image vm packet_record.vm.json
```

読み込み時に `next_packet(FIRST, 21)` を再計算し、番号 `8`、名前 `"東京\0気温"`、気温 `[20, 21]` を `SECOND` の各フィールドと照合します。実行時にも同じ関数を呼んで `current` を更新します。[出力の 2 行目](constants.ja.md#直近-2-回の気温をパケットに入れる)の `true` は、`current` と `SECOND` が一致したことを示します。

### 関数を値として渡して呼び出す

`fn first_line` は関数を値として渡す書き方です。`invoke(fn first_line)` でその関数を呼び出します。例えば次のプログラムでは、`first_line` が返した整数と文字列 `"add"` を `entry` に渡し、`(7, "add")` を表示します。

```cerune
fn first_line() -> i64 { return 7; }
fn entry(line: i64, name: string) -> (i64, string) { return (line, name); }
print(invoke(fn entry, invoke(fn first_line), "add"));
```

[シンボル表の例](../../examples/symbol_order.ceru)では、`sort::stable_indices_by(borrow symbols, fn by_name)` が名前順に並べた添字を返します。`by_name` は 2 件の `Symbol` の名前を UTF-8 のバイト列として比べ、左の名前が右の名前より前に来るときに `true` を返します。v0.13.0 または v0.14.0 開発版を使い、リポジトリの先頭で次のコマンドを実行してください。

```sh
cerune build ir examples/symbol_order.ceru --include-sources -o symbols.ir.json
cerune build vm examples/symbol_order.ceru --include-sources -o symbols.vm.json
cerune run-image ir symbols.ir.json
cerune run-image vm symbols.vm.json
```

どちらも最初の 2 行に `(1, "add", 7)`、`(4, "add", 12)` と表示します。同名の項目は元の添字 1、4 の順です。最後の行に `symbols[0]` を表示すると、先頭には 3 行目の `size` が残っています。

#### 呼び出し先が一つのとき

コンパイラは、プログラム全体から値として使う関数を集めて、関数型ごとに 1〜16 個の候補を保存します。この例で `fn(Symbol, Symbol) -> bool` 型の候補は `by_name` だけです。`invoke` の補助関数 `$invoke_0` が 2 件の `Symbol` を `by_name` に渡します。次のコマンドで保存形式の番号 `format_version` を確認できます。

```sh
cerune inspect-image ir symbols.ir.json --json
cerune inspect-image vm symbols.vm.json --json
```

同じシンボル表でも、保存に使ったコンパイラによって補助関数の処理と保存形式が変わります。

| 保存に使った Cerune | IR | VM | `$invoke_0` が行うこと |
| --- | --- | --- | --- |
| v0.13.0 | 70 | 63 | 関数値をいったん `$match` で始まる名前の変数にコピーしてから `by_name` を呼ぶ |
| v0.14.0 開発版 | 76 | 69 | 受け取った 2 件を直接 `by_name` に渡し、結果を返す |

開発版では、呼び出し先が一つで外側の値を取り込まない場合に、引数を直接渡します。戻り値があるとき、補助関数の本体は呼び出しの結果を返す 1 文です。`void` のときは呼び出しの 1 文です。名前のある関数にも、取り込み欄が空の無名関数 `fn []` にも当てはまります。この形の補助関数を一つでも保存すると、ファイル全体に IR 76・VM 69 を使います。

呼び出し先が一つでも、`invoke(choose(), mark(2), mark(3))` は `choose()`、`mark(2)`、`mark(3)` の順に 1 回ずつ評価します。呼び出しの深さは、シンボル表の例では `$invoke_0` を経て `by_name` に入るときに 1 増えます。

比較する 2 件はどちらも `Symbol` です。順番を入れ替えても型は合いますが、名前の並びは逆になります。そこで読込み時に、補助関数が指定の関数を呼び、引数を受け取った順に渡すことを検査します。[読込みと実行の試験](../../src/ir/image/tests/named_dispatch.rs)では、呼出し先や引数の順番を書き換えると実行前に止まることを確認します。

#### 型引数を指定した関数値を保存する

次のプログラムでは、最初と最後の `print` が `id` を直接呼びます。真ん中の `print` は `f` に保存した関数を `invoke` で呼びます。3 回とも同じ `u8` 用の関数を使い、`1`、`2`、`3` の順に表示します。

```cerune
fn id<T>(x: T) -> T { return x; }
print(id::<u8>(1));
f: = fn id::<u8>;
print(invoke(f, 2));
print(id(3u8));
```

v0.14.0 開発版で最初の 2 行だけを保存すると IR 25・VM 20 です。3 行目で `fn id::<u8>` を値にすると IR 74・VM 67 になります。この 3 行に[名前付き積型を借りる](#名前付き積型を借りる)関数の通常の呼び出しを加えても同じです。4 行目の `invoke(f, 2)` を加えると、候補が `u8` 用の `id` 一つなので IR 76・VM 69 になります。5 行目まで保存しても同じです。

保存した JSON の `generic_origins` には、`T` が `u8` に決まった `id` の記録が 1 件あります。その中の `calls` を見ると、関数を値にした場所と直接呼んだ場所が分かります。

| `span` が指す式 | `function_value` | `inferred` | `argument_spans` が指す箇所 |
| --- | --- | --- | --- |
| `id::<u8>(1)` | 省略 | `false` | `u8` |
| `fn id::<u8>` | `true` | `false` | `u8` |
| `id(3u8)` | 省略 | `true` | `3u8` |

[読み込み処理](../../src/ir/image/generics/references.rs)は、保存したソースの `fn` から `>` までを読み、宣言された関数名と、`argument_spans` にある各引数の位置を確かめます。`u8` のような組み込み型の名前や、数で指定した長さは、保存した型名や数値とも照合します。

外側の関数にある `fn id::<T>` の位置が同じでも、`T` が `u8` と `string` なら、`generic_origins` に 2 件の記録が残ります。型と関数の具体化は合わせて 256 件までです。同じ位置の式は一度だけ解析し、解析する関数値の式は合計 256 KiB までです。

`records` の中で関数型を表す項目には、`variants` に候補の名前が 1〜16 個並びます。関数値には先頭から 0、1、… と数えた番号が入ります。読み込み時に、値にした関数の引数と戻り値の型を確認し、式の位置と候補の番号を照合します。

[保存と読み込みの試験](../../src/ir/image/tests/generic_function_values.rs)では、`fn n::<u8, 2>` と `fn n::<u8, 9>` がどちらも `fn(u8) -> i64` で、指定した長さを返します。最初の関数値の番号を `0` から `1` に変えると、両形式とも実行前に読み込みが止まります。関数値の `function_value` を削るか `false` に変えた場合や、版番号だけを IR 73・VM 66 に戻した場合も同様です。

#### 借用引数のある関数値の保存

[配送伝票の作例](../../examples/borrowed_operations.ceru)では、便の種類ごとに `BatchOps<T>` に二つの関数を保存します。どちらも `fn(borrow T) -> i64` 型で、一方が個数を、もう一方が総重量を求めます。`T` に `Batch<i64>` を当てはめると、候補は `count::<i64>` と `sum_weights` です。`GroupedBatch` では `count_boxes` と `weigh_lots` です。どちらの関数型でも、補助関数は関数値に入っている番号で二つの候補から一つを選びます。v0.14.0 開発版で次のコマンドを試すと、IR 75 と VM 68 のどちらからも `(3, 900)` と `(5, 1200)` が得られます。

```sh
cerune build ir examples/borrowed_operations.ceru --include-sources --array-heap-limit 56 -o manifest.ir.json
cerune build vm examples/borrowed_operations.ceru --include-sources --array-heap-limit 56 -o manifest.vm.json
cerune run-image ir manifest.ir.json
cerune run-image vm manifest.vm.json
```

`fn(Batch<i64>) -> i64` は渡されたレコードのコピーを受け取り、`fn(borrow Batch<i64>) -> i64` は呼び出し元のレコードを読みます。読み込み時には、引数ごとに値渡し、レコードの借用、スライスの借用のいずれかを確認し、選べる関数と引数を渡す命令を照合します。スライスには元の配列のどこからどこまでを読むかも渡します。呼び出しの時点で求めた範囲を、選んだ関数がそのまま使います。

`T: Record` に具体的な型を当てはめた記録があれば、直接呼び出すだけのプログラムもこの形式を使います。読み込み時には型の宣言をたどって名前付き積型であることを確認します。[保存・読み込みの試験](../../src/ir/image/tests/borrowed_function_values.rs)では、同じ配列の異なる範囲を二つ渡す例や、借用の指定を書き換えたファイルを検査します。

#### 同じ関数に異なるしきい値を持たせる

[測定値の例](../../examples/thresholds.ceru)では、`above(18)` と `above(22)` が同じ無名関数から二つの関数値を作ります。関数の本体は一つなので、どちらも同じ `invoke` で呼び出せます。補助関数は、受け取った関数値から `limit` を取り出し、測定値の前に渡します。この例は開発版でも IR 70・VM 63 で保存します。

```sh
cerune build ir examples/thresholds.ceru --include-sources -o thresholds.ir.json
cerune run-image ir thresholds.ir.json
cerune build vm examples/thresholds.ceru --include-sources -o thresholds.vm.json
cerune run-image vm thresholds.vm.json
```

どちらも実行時にしきい値を取り込み、18 を超える件数 `4`、22 を超える件数 `2` を順に表示します。`count` が呼出しの 1 段目、無名関数が 2 段目です。上限を 1 にすると、最初の件数を表示する前に 10 行目の `invoke` で止まります。

`limit` と測定値はどちらも `i64` です。読み込むときは、取り込んだ値を宣言順に取り出し、その後ろに呼出し時の引数を並べるところまで確かめます。[標準ライブラリで検索する例](../../examples/first_alert.ceru)では、取り込みの宣言はアプリにあり、`invoke` は標準モジュールにあります。[両形式の試験](../../src/ir/image/tests/captured_dispatch.rs)では、宣言位置や値の順序、文字列の解放処理を変えたデータが実行前に検出されることも確認します。

[ループと判定関数で同じ値を探す試験](../../tests/support/generic_callbacks.rs)では、最初に `17` と `19` を調べ、条件を満たした添字 `1` で止まります。保存した IR・VM でも、調べた要素とその順序、判定関数の呼出し回数を通常実行と照合します。

#### 実行中に呼ぶ関数を選ぶ

[偶数と正の数を数える例](../../examples/count_matching.ceru)は、同じ配列を 2 回調べます。1 回目は `even` で偶数を 4 個、2 回目は `positive` で正の数を 2 個見つけます。保存したプログラムでも `choose` を実行してから、選んだ関数だけを各要素に適用します。

コンパイラは、同じ関数型の候補を名前順に並べ、先頭から 0、1、… と番号を付けます。一つの無名関数に異なる値を取り込んでも候補は 1 個です。読み込むときは、[番号と呼出し先の対応](../../src/ir/image/tests/multiple_dispatch.rs)に加え、選んだ関数が終わった後に次の候補に進まず元の処理へ戻ることを確かめます。

[行を表示する例](../../examples/visit_lines.ceru)では、`visit` に `fn(i64, string) -> void` を渡します。最初は各行をそのまま表示し、次はファイル名と行番号を添えます。空行にも 2 番が付きます。[出力と停止の試験](../../src/ir/image/tests/void_dispatch.rs)は、引数の評価順、停止までの出力、呼出し後に文字列を解放する順番を扱います。

VM の保存時は、入口や関数ごとに、引数・局所変数・計算途中の値の置き場所を合わせて 256 個まで使えます。[16 個の無名関数で同じ文字列を取り込む試験](../../src/ir/image/tests/multiple_slots.rs)では、すべてを入口で作ると 321 個が必要です。各関数内で作ると入口は 49 個に収まり、IR と VM の両方で `id-0` から `id-15` までを再現できます。個数は現在の生成結果です。

### 固定長配列のフィールドを借りる

v0.14.0 開発版で[配送区間の例](../../examples/dynamic_arrays/borrowed_fields.ceru)を保存します。`graph.edges` は 3 件分で、登録中は先頭の 2 件です。`borrow graph.edges[0 .. graph.length]` を渡し、登録中の区間をループと検索関数で調べます。

```sh
cerune build ir examples/dynamic_arrays/borrowed_fields.ceru --include-sources -o links-ir.json
cerune build vm examples/dynamic_arrays/borrowed_fields.ceru --include-sources -o links-vm.json
cerune run-image ir links-ir.json
cerune run-image vm links-vm.json
```

どちらも `Some{value: 1}` を 2 回表示します。削除済みの区間を探すと、登録中の範囲では `None{}`、3 件すべてを読むと `Some{value: 2}` です。範囲の終わりは実行時に `graph.length` から求めます。

IR 72 と VM 65 は `borrow_fixed_field` に所有元、そこから配列までにたどるフィールド、要素の型と個数を記録します。[読込み時の検査](../../src/ir/image/tests/slices.rs)では宣言した型とフィールドの番号・名前、長さ、借用中の所有元の寿命を照合します。両方の形式を読み込める開発版で実行してください。v0.13.0 で使う場合は、[配列を変数に取り出す書き方](slice-parameters.ja.md)でソースから作り直せます。

### 名前付き積型を借りる

v0.14.0 開発版では、保存する関数に `borrow batch: Batch<T>` のような[名前付き積型](product-types.ja.md)の借用引数があると、少なくとも IR 73・VM 66 が必要です。呼び出されない関数も対象です。[計測値の例](../../examples/borrowed_record.ceru)を保存して実行してみましょう。

```sh
cerune build ir examples/borrowed_record.ceru --include-sources -o batch-ir.json
cerune build vm examples/borrowed_record.ceru --include-sources -o batch-vm.json
cerune run-image ir batch-ir.json
cerune run-image vm batch-vm.json
```

どちらも `2`、`12`、`9` の順に表示し、最後に `{name: "morning", readings: [12, 17]}` を表示します。`snapshot` が借りた `batch` を戻り値としてコピーするので、元の `report` を夕方の値に置き換えた後も朝の計測値を読めます。[関数名で宣言を探す例](../../examples/symbol_index.ceru)でも、`hash::get` が索引を借りるため、同じ形式を使います。

レコードを借りるときは引数を 1 個、配列の一部を借りるときは配列と範囲を表す引数を 2 個記録します。[読込み時の検査](../../src/ir/image/tests/borrowed_records.rs)では、引数名と `borrow` の有無を保存したソースと照合し、借りたレコードの型宣言を確認します。同じ試験で `read(r: Row)` にレコードを値で渡す例は、従来どおり IR 21・VM 16 を使います。

### ゼロ除算を受け取って処理を続ける

[除算の例](../../examples/runtime_capture.ceru)では、`rt::attempt::<i64>(divide(8, 0))` が `Err` に停止理由と `divide` 内の式 `n / d` の位置を入れて返します。`match` で理由を表示した後も処理を続けられます。同じ `divide(8, 0)` を直接呼ぶと、`n / d` で実行が止まります。

次の `attempt` の例では IR 71・VM 64 を使います。まず、除算とループの 2 例をリポジトリの先頭で試してみましょう。出力先には新しい名前を指定してください。

```sh
cerune build ir examples/runtime_capture.ceru --include-sources --call-depth-limit 1 -o capture.ir.json
cerune run-image ir capture.ir.json
cerune build vm examples/runtime_conditions.ceru --include-sources --call-depth-limit 3 -o conditions.vm.json
cerune run-image vm conditions.vm.json --trace conditions.jsonl
```

最初の例は `8 / 2` の結果 `4`、`8 / 0` の停止理由 `division-by-zero`、`continued` を順に 1 行ずつ表示します。

[条件とループの例](../../examples/runtime_conditions.ceru)の出力は、順に `0`、`8`、`4`、`2`、`8`、`4`、`division-by-zero`、`continued` です。`report(0, 2)` は条件の左辺だけで判定を終えます。最後の `report(8, 0)` は `continue` 後の更新式 `divide(i, d)` で `4` を表示してからゼロ除算の理由を返します。

呼出し深さは `report`、`inspect`、`divide` の順に 1、2、3 です。`--call-depth-limit 2` で保存し直すと、`0` を表示した後、9 行目の `divide(n, d)` を呼ぶ位置で上限を超えます。このときは `attempt` の中でもプログラム全体が止まります。

[実行記録](../../src/ir/image/tests/runtime_attempt.rs)には、ソースに書いた `if` の判定が終わると、その条件式の番号と位置が残ります。整数の二項演算（加減乗除、剰余、シフト）にコンパイラが加えた検査は分岐の記録から省きます。

最初のコマンドの `examples/runtime_capture.ceru` を次のファイルに替えると、整数の桁あふれと真偽値の短絡評価を試せます。保存先と `run-image` には同じ新しいファイル名を指定します。

- [整数演算の例](../../examples/runtime_arithmetic.ceru)では、`packet_size(3, 4)` が 12 バイトの本文に 8 バイトを足して `20` を返します。続く 2 件では、乗算、加算の順に `u64` の上限を超え、どちらも `integer-overflow` と表示します。`1u64 << 64` では `invalid-shift-count` と表示します。
- [真偽値の例](../../examples/runtime_boolean.ceru)では、`false && positive(0)` と `true || positive(0)` の結果が左辺で決まり、`false` と `true` を表示します。次の `positive(0)` は `0` を表示してからゼロ除算を起こし、呼出し側が `division-by-zero` を表示します。最後の `positive(3)` では `3` と `true` を表示します。

`n` が `i64` のとき、単項の負号を使う `rt::attempt::<i64>(-n)` も保存できます。[整数変換の例](../../examples/runtime_conversion.ceru)は `-1`、`0`、`255`、`256` の順に `u8` への変換を試します。最初と最後の値で `integer-conversion-out-of-range` を受け取り、処理を続けて `continued` を表示します。

#### 添字で配列の要素を読む

[添字の例](../../examples/runtime_index.ceru)は、固定長配列 `fixed` の 2 要素を動的配列 `values` にコピーします。`fixed[-1]` と `values[array_len(values)]` はどちらも `array-index-out-of-bounds` を返し、その間に `values[1]` から `20` を読みます。続けて `values[1] = 30` を実行すると、`[10, 30]`、`[10, 20]` の順に表示されます。

この例の `attempt` は既存の配列を借りて添字を一度だけ求めます。[読込み試験](../../src/ir/image/tests/runtime_guards_ir.rs)では、検査と読取りで同じ配列と添字を使うことを確かめます。要素数を確保済みの容量に替えたり、停止理由や式の番号を変えたりしたデータは、IR と VM のどちらも実行前に拒否します。

#### 浮動小数点数から整数へ変換する

コンパイラは `attempt` 内で `f32` や `f64` から整数へ変換する処理を保存できます。[変換の試験](../../src/ir/image/tests/runtime_attempt/float.rs)では、`convert<u8>(42.5)` は `conversion-inexact`、`round<u8>(255.5)` は `conversion-out-of-range`、`saturating_round<u8>(255.5)` は `255` を返します。読込み時に、入力の型に合う上下限と丸め方も照合します。

#### 精度を保てる数だけを変換する

v0.14.0 開発版では[浮動小数点数の例](../../examples/runtime_float.ceru)を最後まで保存して実行できます。次の三つの結果を受け取った後、呼出し側は `continued` を表示します。

| `attempt` に渡す式 | 結果 | 理由 |
| --- | --- | --- |
| `f32(0.5)` | `0.5` | 2 分の 1 は 2 進数で正確に書けます。 |
| `f32(0.0 / 0.0)` | `conversion-nan` | 幅を変える前に NaN を検出します。 |
| `f32(16777217)` | `conversion-inexact` | この付近で `f32` が表せる整数は 16777216、16777218 と 2 ずつ増えます。 |

読込み時には、変換の対象と検査した値、型ごとの定数、検査を通る順序、停止理由と式の位置を照合します。この例の後半には開発版の読込み処理が必要です。

コマンドの `ir` と `vm` を入れ替えると、同じ例を両方の形式で試せます。

#### 借りた範囲の長さを調べてから読む

v0.14.0 開発版では、[スライスの例](../../examples/runtime_slice.ceru)と[配列への代入の例](../../examples/runtime_assignment.ceru)も IR 71・VM 64 に保存して実行できます。リポジトリの先頭で次のコマンドを試してみましょう。

```sh
cerune build ir examples/runtime_slice.ceru --include-sources -o slice.ir.json
cerune run-image ir slice.ir.json
cerune build vm examples/runtime_assignment.ceru --array-heap-limit 32 --include-sources -o assignment.vm.json
cerune run-image vm assignment.vm.json
```

`values` の中身は `[10, 20, 30, 40]` です。`borrow values[1 .. 3]` で借りた範囲には `20` と `30` が入ります。`read` はまず、この範囲の先頭を 0 として添字を調べます。添字が有効なら、元の配列での開始位置 1 を足して値を読みます。

| 操作 | 表示 | 理由 |
| --- | --- | --- |
| 借りた範囲の添字 0 を読む | `20` | 元の配列の添字 1 にあたります。 |
| 借りた範囲の添字 2 を読む | `array-index-out-of-bounds` | この範囲で使える添字は 0 と 1 です。 |
| `values[1 .. 5]` を借りる | `array-range-out-of-bounds` | 終了位置 5 が元の配列の長さ 4 を超えています。 |
| 元の配列の添字 3 を読む | `40` | 失敗を受け取った後も元の配列を読めます。 |

#### 行と列を確認してから書き込む

`update` は毎回、2 行 2 列の `i64` 配列を作ります。`rows[row][column(col)] = replacement(divisor)` では、列を求めると `column`、右辺を計算すると `value` が表示されます。出力を追うと、各呼出しがどこまで進んだか分かります。

| 呼出し | 結果より先に表示する行 | 結果 |
| --- | --- | --- |
| `update(2, 0, 0)` | なし | `array-index-out-of-bounds` |
| `update(0, -1, 0)` | `column` | `array-index-out-of-bounds` |
| `update(0, 1, 0)` | `column`、`value` | `division-by-zero` |
| `update(0, 1, 3)` | `column`、`value` | `8` |

成功時は検査した行と列に `24 / 3` を書き込み、`rows[0][1]` から `8` を読みます。上のコマンドで指定した 32 バイトは 4 要素 1 組の容量です。各呼出しが配列を解放してから戻るので、次の呼出しも同じ上限で実行できます。

[保存と読込みの試験](../../src/ir/image/tests/runtime_attempt/arrays.rs)で、ソースと保存後の出力、呼出し順、分岐、失敗した式の位置を比較します。読込み時には、比較する範囲、書き込む添字、停止理由、配列を解放する位置も検査します。

#### 保存と実行に使う Cerune を選ぶ

Windows で `examples` の 9 本を試しました。配布版 v0.13.0 と v0.14.0 開発版は、どちらも `cerune --version` で `cerune 0.13.0` と表示し、保存形式には IR 71・VM 64 を使いました。

| 例 | 配布版で保存し、開発版で実行 | 開発版で保存し、配布版で実行 |
| --- | --- | --- |
| `runtime_capture`、`runtime_conditions`、`runtime_arithmetic`、`runtime_boolean`、`runtime_conversion`、`runtime_index` | 6 本ともソースから実行したときと同じ出力 | 6 本とも同じ出力 |
| `runtime_float`、`runtime_slice`、`runtime_assignment` | 配布版が保存時にエラーを報告 | 配布版が出力前に読込みエラーを報告 |

下段の 3 本は、開発版の実行ファイルをパスで指定して `build` と `run-image` を実行してください。どちらの形式でもソースから実行したときと同じ出力を確認しました。開発版では、v0.13.0 が IR 70・VM 63 で保存した [`invoke` を使うシンボル表](../../examples/symbol_order.ceru)も読み込めます。

### 固定長配列の中の動的な行をコピーする

外側の2次元が固定長で、内側の行だけが動的な配列をコピーする例です。従来の形式で保存できます。

```cerune
mut a: [[[i64]; 1]; 1] = [[array_copy([2])]];
print(a);
b: = a;
a[0][0][0] = 9;
print(b);
print(a);
```

`b: = a;` で、元の行とコピーした行にそれぞれ8バイトが必要です。[実行試験](../../tests/main_entry/images.rs)では、ソースからの実行と保存済みの IR・VM で、表示と停止位置を照合します。

| `--array-heap-limit` | 実行結果 |
| --- | --- |
| `15` | `[[[2]]]` を表示し、`b` へのコピーで `allocation-limit-exceeded` と診断して停止 |
| `16` | `[[[2]]]`、`[[[2]]]`、`[[[9]]]` の順に表示。`a` を更新しても `b` には元の値が残る |

文字列と行を一緒にコピーしたり、同じ型の行を複数コピーしたりできます。たとえば `type P { t: [[i64]; 1], s: [[i64]; 1] }` では、元の値が 16 バイト、コピー先も 16 バイトを使います。上限が 31 バイトのときは、2 番目の行のコピーで停止します。読込み時には、各行が元のレコードのどのフィールドから来たか、ループが最後の要素までコピーするかを確認します。

列挙値の `[string; 2]` にリテラルだけを入れた例は従来と同じ IR 22・VM 17 です。[1 個目の文字列を `concat` で作る例](../../src/ir/image/tests/enum_arrays.rs)では、選んだタグに対応する文字列の保持・解放も記録するため、IR 35・VM 30 を使います。

[送信待ちのパケット](../../experiments/images/packet_queue.ceru)で、固定長と可変長の配列を一緒に扱ってみましょう。`FIRST` の初期式は、`match` で `Transfer::Resume { next: 7 }` から取り出した番号 `7` と、`array_len(AB)` で求めた長さ `2` を `header` に渡します。IR 66・VM 59 を読み込むと、[番号の選択からヘッダー `[7, 2]` の作成までを再計算します](#選んだ整数を定数関数に渡す)。次のコマンドは IR を保存し、そのファイルから実行します。両方の `ir` を `vm` に替えると、同じ手順を VM でも試せます。

```sh
cerune build ir experiments/images/packet_queue.ceru --include-sources -o queue.json
cerune run-image ir queue.json
```

```text
true
false
[{header: [7, 2], payload: [65, 66]}]
```

1 件分を予約したので、最初の追加だけが成功します。番号とデータ長を表す `header` は 2 バイトの値として、`payload` は要素を順にコピーして保存します。2 件目の追加は満杯を示す `false` を返し、キューには 1 件目が残ります。[読込み試験](../../src/ir/image/tests/enum_arrays.rs)では、同じ型のフィールドを入れ替えたデータを実行前に検出します。

### IR 60 または VM 53 で 8 MiB を超える場合

Ribuné のように補助関数が数千個あると、引数や VM の変数の置き場所（スロット）ごとに同じ項目名を何度も書くことになります。IR 60 または VM 53 で 8 MiB を超えた場合は、その経路の項目名をヘッダーにまとめ、各行を JSON 配列で保存します。8 MiB ちょうどまでのデータは従来のバイト列を保ちます。

| 形式 | ヘッダーに記録する列の順序 | `count: i64` の例 |
| --- | --- | --- |
| IR 61 | `"parameter_fields":"borrow,id,name,ty,span"` | `[null,3,"count","i64",[1,12,22]]` |
| VM 54 | `"slot_fields":"name,ty,borrowed,mutable"` | `["count","i64",false,false]` |

IR の `id` は BindingId です。引数の宣言範囲 `span` とキーワード `borrow` の位置は `[ファイル番号,開始位置,終了位置]` で表します。位置は UTF-8 のバイト数で数え、終了位置は範囲の直後を指します。`borrow` がなければ先頭の列は `null` です。VM は借用と再代入の可否を表す二つの真偽値を、`false` の場合も記録します。

読込み時にはヘッダーと各行を検査し、項目名を各行に戻した IR 60 または VM 53 のバイト数を数え直します。その値が 8 MiB を超え、実際のファイルは 8 MiB 以内に収まることを確認します。関数の数、番号、ソースの容量の上限は従来どおりです。

### 同じ表示を65回書くと、どの形式になるか

`print(1);` では文と値に1個ずつ番号が付きます。64行なら最後の番号は127で、IR 14・VM 9 に収まります。65行では129まで使うため、IR 24・VM 19 に保存します。[番号の検査](../../src/ir/image/tests/origins.rs)では、このデータの版だけを IR 14・VM 9 に書き換えると、再生前に拒否することも確かめます。

| IR | VM | NodeId | BindingId (IR) |
| --- | --- | --- | --- |
| 1–13 | 1–8 | 0–63 | 0–63 |
| 14 | 9 | 0–127 | 0–63 |
| 15 | 10 | 0–255 | 0–63 |
| 16 | 11 | 0–511 | 0–63 |
| 17–19 | 12–14 | 0–511 | 0–127 |
| 20–33 | 15–28 | 0–1,023 | 0–255 |
| 34 | 29 | 0–4,095 | 0–1,023 |
| 35, 55 | 30 | 0–16,383 | 0–4,095 |
| 36–42 | 31–36 | 0–32,767 | 0–8,191 |
| 43–46, 49, 58 | 37–40, 43, 51 | 0–65,535 | 0–16,383 |
| 47–48, 50–54, 56–57, 59 | 41–42, 44–50, 52 | 0–131,071 | 0–32,767 |
| 60–76 | 53–69 | 0–262,143 | 0–65,535 |

IR の BindingId はプログラム全体で数えます。VM は入口や関数ごとに、引数・ローカル変数・コンパイラが作る一時変数の置き場所を数えます。VM 18 までは各64個、VM 19 以降では各256個まで記録できます。

[変数の検査](../../src/ir/image/tests/origins.rs)では、17個の関数に計65個の引数を持たせます。各関数の引数は最大4個なので、IR 24 と VM 1 で保存できます。1つの関数で65個目を使うと VM 19 が必要です。分岐の合流点では、どの経路から来ても値が入っている変数だけを読めます。

JSON の上限は IR 47〜54・56〜76 と VM 41〜69 が8 MiB、IR 36〜46・55 と VM 31〜40 が2 MiB、IR 35・VM 30 が1 MiB、IR 34・VM 29 が512 KiBです。従来の JSON の上限は、通常16 KiB、動的配列で32 KiB、一次元配列全体の表示で64 KiB、多次元配列や型宣言で128 KiBです。IR 24・VM 19 では、[文字列配列をコピーする例](../../examples/ir_stages/owned_values.ceru)のように、保持や解放の処理で命令が増えた場合も128 KiBまで保存できます。読み手はファイルに記録された版の上限を検査します。

[標本を集計する例](../../examples/sample_window.ceru)は、標準モジュールとコンパイラが作る補助関数を含めて57関数です。NodeId が1,023を超えるため、IR 34・VM 29 を使います。[容量の試験](../../src/ir/image/tests/large.rs)では、関数の上限を従来の64個から128個に、JSON を512 KiBに広げても、VM の入口と各関数で命令数が2,050以内、変数の置き場所が256個以内に収まることを検査します。

### 必要な区間だけを文字列にする

[UTF-8 の例](../../experiments/images/utf8_slice.ceru)は、先頭と末尾に `255` を置き、その間の「海」と NUL を読みます。IR 35・VM 30 では、標準モジュールと補助関数を含めて512関数、JSON で1 MiBまで保存できます。

| 渡す区間 | `try_from_utf8_slice` の結果 | 読み方 |
| --- | --- | --- |
| `field[1..5]` | `Ok{text: "海\0"}` | 「海」の3バイトと NUL の1バイトを保持 |
| `field[1..3]` | `Invalid{offset: 0}` | 途中で切れた文字の先頭は、渡した区間の0バイト目 |
| `field[5..5]` | `Ok{text: ""}` | 先頭と末尾が同じなら空文字 |

読み手は復号命令の位置を同梱の `std:string` で確かめ、開始位置と終了位置が同じ配列の長さや同じ区間から来ているかを検査します。`Ok` には文字列の解放が必要です。`Invalid` には整数だけが入ります。[読込み試験](../../src/ir/image/tests/utf8.rs)では、区間の両端を入れ替えたり、解放する選択肢を変えたりすると実行前に検出できることを確かめます。

[パケットから名前を読む例](../../examples/packet_fields.ceru)と[パスを切り出す例](../../examples/path_record.ceru)は、標準モジュールの関数まで含めると IR の JSON だけが 1 MiB を超えます。コンパイラは IR 55・VM 30 を選びます。IR 55 は IR 35 の命令、ソースのバイト数・関数の総数・各 ID の上限、出自の検査を引き継ぎます。

IR 55 の読込み時には、受け取った JSON と、読み取った値を保存時と同じ書き方で JSON に戻したものが、ともに 1 MiB を超え、2 MiB 以内に収まることを確かめます。たとえば、空白やエスケープ表記を加えただけで 1 MiB を超えたファイルは、IR 55 として読み込むとエラーになります。

[行列の更新](../../examples/runtime_failures/array_update.ceru)では、`4` を表示した後に `matrix[1][2] = replacement();` に進みます。

| 実行順 | 検査する位置 | 結果 |
| --- | --- | --- |
| 1 | 行の `[1]` | 2行目を選ぶ |
| 2 | 列の `[2]` | 2列しかないため、この添字の位置で `array-index-out-of-bounds` が発生 |
| 3 | 右辺の `replacement()` | 列の検査で停止したため呼出し前に終了 |

IR には添字ごとの式とソース位置、VM には検査済みの添字の数と代入先を保存します。行の型は最終要素の型と、外側から並べた長さで表します。たとえば `[[i64; 3]]` は外側が動的で、各行は `{"leaf":"i64","dimensions":[3]}` です。行自体が動的な場合は長さに `null` を使います。

動的な行をコピーすると、内側のループが行を埋め、外側のループが完成した行を格納します。[読込み試験](../../src/ir/image/tests/nested.rs)では、行の途中へ飛ぶ命令や、検査した列と異なる列を解放する命令を拒否します。行を表示する関数は改行を親に任せるため、`print([[1], [2]]);` の出力は1行です。

[買い物の合計を求める例](../../examples/shopping_total.ceru)では、`for (price: u64 in prices)` が開始時に配列をコピーし、120・250・80 を順に足します。合計は 450、お釣りは 50 です。コンパイラが作る長さの取得、添字の初期化、条件判定と更新は同じ `for` の位置を指します。VM はその位置と命令の並びから、`continue` で次の要素へ進む場所を確かめます。

[配列をコピーして書き換える例](../../experiments/images/changed.ceru)で、関数は先頭の値に 3 を足した配列を返します。出力は元の先頭 `37`、コピーの先頭 `40`、その次の `-21` です。各要素を個別に表示します。

[配列全体を表示する例](../../experiments/images/display.ceru) では、コピーを取ってから元の配列を書き換えます。`print(saved)` は `["月曜", "火曜"]`、`print(days)` は `["月曜", "風\n雨"]` と表示します。文字列の中の改行は `\n` の2文字で読めます。

コンパイラが生成する関数は配列を借りて、左括弧、必要な区切りと各要素、右括弧、改行を順に出力します。保存した IR と VM 命令には各出力のソース位置と引用符の指定が残ります。[読込み時の検査](../../src/ir/image/tests/display.rs) では、表示用の関数の外に断片の出力命令がある場合や、文字列以外の要素に引用符を付けた場合にエラーを返します。

`items[i] = rhs();` では、まず `i` を評価し、範囲外なら `rhs` を呼ぶ前に添字の位置で停止します。VM は検査済みの添字をスタックに残し、その上で右辺を計算します。[読込み試験](../../src/ir/image/tests/fixed.rs)では、検査と代入が指す配列や NodeId が異なる場合、途中で添字を消費する場合などを検出します。

[1 バイトからチャンネル番号を取り出す例](../../experiments/images/channel.ceru)では、`(header >> 4u8) & 7u8` を保存します。214 は 2 進数で `11010110` です。右に 4 桁ずらすと `1101`、下位 3 ビットを残すと `101` で、答えは 5 です。[全 256 通りの試験](../../src/ir/image/tests/machine.rs)では、読み戻した関数の結果を整数の割り算と余りで計算した `(header / 16) % 8` と照合します。

たとえば `255u8` は型名と値を保存します。読込み時に値が 0〜255 に入るか検査し、加算時には `u8` の規則で桁あふれを調べます。`f32` のリテラルには IR で元の数値表記を、VM で丸めた後の 32 ビットを保存します。

[VM の検査](../../src/ir/image/machine/verify.rs)は命令 0 から始まり、[短絡評価で実行を省く経路](../../src/ir/image/tests/logical.rs)も含めて分岐の両側を調べます。合流や反復で同じ命令に再び到達したときに照合できるよう、命令ごとに実行直前のスタックの型や初期化済みの変数を記録します。合流点ではスタック上の値の個数と型が一致し、どの道から来ても初期化済みの変数だけを読めます。反復で初期化済みの変数が減ったときは、その先をもう一度調べます。型違い、飛び先の誤り、未初期化の読取りがあれば、最初の `print` より前にエラーになります。

検査器は記録のコピーを使って命令を一つ進め、行き先に記録があればその内容と照合します。新しく記録するときに、作業中の状態をもう一度コピーするのは、ほかの行き先が残っている場合だけです。最後の行き先には、スタックの空き容量を縮めてから作業中の状態を直接渡します。

[IR の読込み](../../src/ir/image.rs)は旧実験形式 1〜5 にも対応します。形式 6 では `f64`、`while`、`void` 関数と単一ファイルの番号 0 を追加しました。両経路とも実行規則の版は 1 です。以下は以前から読める例です。

| ソースで試す計算 | 保存前後で照合する結果 |
| --- | --- |
| `print(7);` の後に `print(40 + 2);` | 順に `7`、`42` を表示して終了 |
| `value: i64 = 40; print(value + 2);` | `value` の宣言を参照して `42` を表示。宣言と参照のID・型・ソース位置も保存前と一致 |
| `mut value: i64 = 40; value = value + 2; print(value);` | 右辺で更新前の `40` を読み、更新後の `42` を表示 |
| `fn next(value: i64) -> i64 { return value + 1; }` を `print(next(41));` から呼ぶ | `42` を表示。関数定義、引数、呼出し式、戻り式のソース位置も一致 |
| `7` を表示し、`9223372036854775807 + 1` を計算 | 表示済みの `7\n`、停止理由 `integer-overflow`、加算のNodeIdとSpanが一致。保存した本文から `sum.ceru` の3行7列を復元 |

読み手は形式と意味の版、入口、型付きの操作、重複するNodeId、SourceId、本文内のUTF-8バイト範囲を確認します。ファイルのサイズと NodeId の上限は上表のとおりです。文字列と配列に使えるバイト数、呼出し深さも保存し、読込み時に検査します。本文は診断位置の照合に使います。保存した本文だけを `10 + 1` に書き換えても、読み戻したIRの `40 + 2` は `42` を返します。[実装と異常系テスト](../../src/ir/image/tests.rs)

変数の宣言を読み込むときは、初期値の型を確認してから、宣言のBindingId・名前・型を登録します。変数を読むときは、記録されたIDで宣言を探し、名前と型を照合します。例えば、`i64` の加算の左辺が `bool` の変数を指すと、読み込み時にエラーになります。テストでは自己参照、後で宣言する変数の参照、IDの重複も検査します。

形式3の代入文は、代入先のID・名前・型と右辺の式を保存します。読み込み時は宣言の `mut` と右辺の型を検査します。実行時に右辺の加算で桁あふれが起きると、加算の位置で停止し、それまでの出力を保持します。形式1の整数表示・加算と形式2の変数宣言・参照も読み戻せます。

形式4では、単一ソースに書いた関数のうち、引数が `i64` または `bool` で、本文が分岐せず最後の `return` で同じ2型のいずれかを返すものを扱います。読み手は全関数のID・名前・引数の型と順番・戻り値の型を先に確認し、各本文とトップレベルの呼出しを照合します。各関数の引数と局所変数は、その関数の本文で参照できます。

`7` の表示後に `next(9223372036854775807)` を呼ぶ例では、保存前後とも出力 `7\n` を保持し、関数内の `value + 1`（2行12列）で `integer-overflow` になります。テストでは引数の左からの評価順と、再帰が保存した呼出し深さ上限で止まることも照合します。

形式5では、`if` の条件式と両側の文を保存します。読み込み時に条件が `bool` であること、各変数が宣言された範囲から参照されること、値を返す関数がどちらに進んでも `return` に達することを確認します。片側だけが `return` する場合は、`if` の後の文も調べます。

例えば、`true` 側で `1` を表示して `n + 1` を返し、`false` 側で `2` を表示して `1 + n` を返す関数に、`i64` の最大値を渡します。保存前後とも、選んだ側の数字まで表示して、その側の加算の位置で停止します。[分岐のテスト](../../src/ir/image/tests/branches.rs)

`cargo test --lib ir::image::` で旧形式・現行形式・不正ファイルを検査します。`cargo test --test main_entry images::` は CLI の実行結果と記録を比較します。

## 保存したプログラムを配布する

[ゼロ除算を受け取る例](../../examples/runtime_capture.ceru)を使います。配布先にも、このファイルを読み込める Cerune が必要です。まず `inspect-image` でファイル名と利用する操作を確認します。保存ファイルにはソース全文が含まれるので、文字列やコメントも含め、公開できる内容を確認してから `--include-sources` を指定します。

```sh
cerune build ir examples/runtime_capture.ceru --include-sources -o capture.ir.json
cerune inspect-image ir capture.ir.json
cerune release ir capture.ir.json --include-sources -o capture-kit
cerune inspect-release ir capture-kit --json
cerune run-image ir capture-kit/program.ir.json
```

`release` は次の 3 ファイルを新しいディレクトリに作ります。受け取った人はそのディレクトリだけを移動して検査できます。アプリが動くのは最後の `run-image` です。出力は順に `4`、`division-by-zero`、`continued` です。

| ファイル | 確認できる内容 |
| --- | --- |
| `program.ir.json` または `program.vm.json` | ソースと命令を含む保存ファイル。受け取ったバイト列をそのまま収録 |
| `release.json` | 形式と意味の版、呼出し深さと容量の上限、同梱ソース、操作、配布時に読めた Cerune の版と実行ファイルの SHA-256 |
| `SHA256SUMS` | 上の 2 ファイルの SHA-256 |

`inspect-release` は現在の Cerune で命令を読み、検査した内容と目録、ファイル名、ハッシュを照合します。欠落・追加・不一致、読めない形式は検査エラーになります。同梱のハッシュは転送時の破損検出に使います。配布者から信頼できる経路で `release_sha256` を受け取った場合は `--release-sha256 <digest>` も指定して、目録自体を照合できます。

[登録アプリ](../../examples/project/Cerune.toml)を配る場合は、アプリ名と入口、許可ファイルがあればその SHA-256 と要求名も記録できます。次の例は引数を渡さずに実行すると `5` と表示します。

```sh
cerune project build vm count --manifest examples/project/Cerune.toml --allow-read examples/project --include-sources -o count.vm.json
cerune release vm count.vm.json --manifest examples/project/Cerune.toml --target count --include-sources -o count-kit
cerune inspect-release vm count-kit --manifest examples/project/Cerune.toml --target count --json
cerune run-image vm count-kit/program.vm.json
```

配布元で指定する目録とアプリ名は、保存した入口と同じ名前のものを選びます。配布先で `--manifest` と `--target` を付けると、手元の設定と配布時の記録を照合できます。許可や接続先は実行時に配布先の利用者が決めます。認証情報は利用者の手元で管理してください。

`--json` の `release_sha256_checked` と `project_checked` は、それぞれ指定した値と設定を照合したかを示します。更新時は `release.reader_at_release` と `reader` を見比べてください。同じ版名の開発ビルドでも対応する命令が異なることがあります。手元で読み込めないときは、配布時に確認したビルドを使うか、手元の版でソースから再構築して結果を照合します。

### 配布先で開けるかを確かめる

梱包時に確認できるのは入口のファイル名です。同じ名前の入口を使うプロジェクトが複数あるときは、`inspect-image` に出る各ソースの SHA-256 を手元のファイルと照合してから、配布対象を選びます。配布元が署名を提供する場合、その署名を信頼できる鍵で検証する手順も必要です。

Windows x86-64 で配布フォルダーを移し、次の結果を確認しました。実行するファイルの版と容量を両方確かめると、手元の読込みエラーを調べやすくなります。

| 移したファイル | 開発版で実行した結果 | v0.12.0 の実行器で同じファイルを読んだ結果 |
| --- | --- | --- |
| 下記の旧形式（IR 6・VM 1） | `7` を出力し、`integer-overflow` で停止 | 同じ出力、理由、NodeId、バイト範囲 |
| `runtime_capture.ceru` の IR 71・VM 64 | `4`、`division-by-zero`、`continued` | 未対応の形式として実行前に停止 |
| 登録アプリ `count` | `5` | IR・VM ともに旧版のファイル上限 128 KiB を超えて読込み時に停止 |

v0.11.0 は `run-image` の導入前です。元のソースをその版の実行器で試します。

## 保存したファイルを更新後のコンパイラで試す

v0.14.0 開発版は、IR 75・VM 68 までの従来の形式も、ファイルに記録された版に従って読み込みます。例えば、v0.13.0 で保存した[シンボル表](#呼び出し先が一つのとき)では、補助関数が関数値を変数にコピーします。[従来の形式の読み込み試験](../../src/ir/image/tests/legacy_dispatch.rs)では、このコピーも含めて検査し、保存した手順で実行します。

標準モジュールを使わない場合や、使った標準モジュールの名前・版・本文がすべて今のコンパイラの同梱版と一致する場合は、従来のファイルをそのまま使えます。[照合の対象](../../tests/modules/upgrade_v013.rs)には、ほかのモジュールを経由して取り込んだものも含まれます。

例えば[層の接続を調べるプログラム](../../examples/layer_chain.ceru)は `std:collections::transform` の `try_fold_rows` を使います。保存ファイルにはモジュールの全文が入っています。`map_rows` が加わる前のファイルを今のコンパイラで開くと、`inspect-image` と `run-image` は本文の違いを報告します。

使いたいコンパイラで `build ir` または `build vm` に `--include-sources` を付け、信頼できる元のソースから作り直してください。この例の候補は外側の値を取り込まない `connect` 一つなので、今の開発版で作り直すと IR 76・VM 69 になります。

### 以前のファイルで出力と停止位置を確かめる

[開発版 13ef31b1](https://github.com/Cerune-Lang/Cerune/commit/13ef31b16904cf2863776e8b85264db6f6b0bbab) で作った [IR 形式 6](../../tests/fixtures/images/next.ir6.json) と [VM 形式 1](../../tests/fixtures/images/next.vm1.json) を使います。版番号はファイルの先頭で確かめられます。実行規則はどちらも版 1 です。

```sh
cerune run-image ir tests/fixtures/images/next.ir6.json --diagnostic-format runtime-v1
cerune run-image vm tests/fixtures/images/next.vm1.json --diagnostic-format runtime-v1
```

| 呼出し | 確かめること |
| --- | --- |
| `next(6)` | `7` を表示する |
| `next(9223372036854775807)` | `n + 1` で `integer-overflow` を報告し、終了コード 1 で止まる。NodeId は 1、ソース先頭からのバイト範囲は `55..60` |

[回帰試験](../../tests/main_entry/images.rs)は元の `.ceru` がないディレクトリで、記録の有無を変えて実行します。どちらでも先に表示した `7` と診断が一致し、記録を選んだときは[保存当時の呼出し・復帰・停止の履歴](../../tests/fixtures/images/next.jsonl)と全バイトが一致すれば合格です。

読込み時に型、参照先、ソース位置、呼出しの上限を調べます。配布元は実行者が確認してください。IR・VM の配布方式を決める際には、ソースの同梱方法、必要なランタイム、最適化前後の命令と出自をどう記録するかも決めます。

## 依存方向と実装順序

各コード生成器は、共通のフロントエンドが作った IR を受け取り、Cerune の計算規則に従って命令を書き出します。CLI が利用する生成器を選びます。生成器を個別に配布する必要が生じた時点で、crate の分割方法やプラグインの ABI を決めます。

| 対象 | 現在の検査 | 次に確かめること |
| --- | --- | --- |
| IR・VM | IR 形式 6〜76 と VM 形式 1〜69 で、CLI と Rust API からの出力、呼出し、停止位置を照合 | 固定長配列を二段以上重ねた場合のコピーと、配布時に含めるソースを検討する |
| Native | `build` でリンクし、`release` で配布物の内容、必要なランタイム、出自を検査 | 入出力を追加したら、必要なライブラリとマニフェストを更新し、失敗時の出力と診断を比較 |
| [Lean・K の検証実験](lean-k-verification.ja.md) | 分岐とループの例で、計算結果や停止位置を実行記録と照合 | 扱う命令を増やすたびに、正常な例と、誤った規則を検出できる例を追加 |

着手する順番は[ロードマップ](language-roadmap.ja.md)で管理します。

## 未確定事項

Native は Clang で実行ファイルを作り、対象 OS のランタイムを使います。今後は依存ライブラリの同梱、IR・VM 形式をサポートする期間と移行方法を決めます。
