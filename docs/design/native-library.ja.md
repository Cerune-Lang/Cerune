# Linux x86-64 で Cerune の関数を C から呼ぶ

[English](native-library.en.md)

同じ数値関数を何度も測るときは、共有ライブラリを一度読み込み、引数を変えながら呼び出せます。[実行例](../../experiments/host_calls/README.md)では、加算と減算を C から呼び、桁あふれの直後にも次の減算が成功することを確認できます。

## 関数を選んで生成する

[実験用の Rust API](../../src/codegen/x86_64/library.rs) では、生成先、呼出し規約、公開する関数を指定します。生成先は現在 `x86_64-unknown-linux-gnu` です。共有リンクは呼出し側で行います。[build native](native-build.ja.md) は引き続き実行ファイルを作ります。

```rust
use cerune_lang::{
    codegen::x86_64::{Target, library::{Abi, Options, emit_library}},
    modules,
};

let source = "pub fn contrast(x: i32, y: i32) -> i32 { return x - y; }";
let compilation = modules::from_source(source).unwrap();
let options = Options::new(Target::X86_64UnknownLinuxGnu, Abi::Checked);
let library = emit_library(&compilation, &["contrast"], options).unwrap();
let header = library.c_header();
let manifest = library.export_manifest();
let asm = library.native_program().render_asm().unwrap();
let object = library.native_program().assemble().unwrap().object;
```

[WAT の関数公開](wat-library.ja.md)と同様に、入口モジュールで宣言した `pub fn` を名前で選びます。コンパイラはモジュール全体を検査し、指定した関数のコードと必要な定数、診断を出力します。入口の `main` やトップレベルの実行文がある場合は生成時に診断します。

- 関数名には ASCII の英数字と下線を使います。引数は値渡し、戻り値は1個です。`bool`、符号付き・符号なしの8、16、32、64ビット整数、`f32`、`f64` が使えます。
- 関数内では算術、比較、分岐などを使えます。関数呼出し、入出力、動的確保、借用、集約値、外部宣言、ジェネリック関数の直接公開は対象外です。呼出しごとの作業領域はスタックにあり、ライブラリの初期化や終了処理は不要です。

## C に結果と失敗を返す

生成した C11 ヘッダーを使います。1回の生成で全関数に同じ方式を選びます。

| 方式 | C から見た宣言の例 | 結果 |
| --- | --- | --- |
| `Abi::Direct` | `double cerune_export_add(double, double);` | 値を直接返します。生成した命令に実行時診断の経路があれば、その位置で `Checked` の利用を案内します。 |
| `Abi::Checked` | `const char *cerune_checked_contrast(int32_t, int32_t, int32_t *);` | 成功時は末尾のポインタへ値を書き込み、`NULL` を返します。失敗時は書込み前の値を保ち、診断を返します。 |

たとえば `INT32_MIN - 1` では `runtime-v1` の失敗理由、ノード番号、ファイル番号、バイト位置を読めます。診断は改行と NUL で終わる読み取り専用の UTF-8 文字列です。次の呼出し後もライブラリを読み込んでいる間は有効です。長く保管するときはアンロード前にコピーします。

出力先には戻り値の型に合う、整列した書込み可能な領域を渡し、呼出しが終わるまで保持します。`NULL` を渡すと計算前に `cerune: Native result pointer is null` を返します。それ以外のアドレスの有効性は C 側で保証します。信頼できるコードを同じプロセスで実行するための API です。無限ループや物理スタックの不足に備える場合はプロセス側で制限を設けます。

引数は [System V AMD64 の規則](https://gitlab.com/x86-psABIs/x86-64-ABI/-/merge_requests/61/commits)に従い、狭い整数は宣言されたビット幅から符号拡張またはゼロ拡張します。浮動小数点の照合には通常の SSE 設定（最近接偶数丸め、非正規化数を保持、例外をマスク）を使います。

## 生成結果を調べる

`program()` には選択前の全関数を含む HIR が残ります。`export_manifest()` の `cerune-native-library-v1` は公開順に名前、シンボル、引数と結果の型、HIR 関数番号、宣言名のファイル番号とバイト範囲（末尾を除く）を記録します。失敗時の位置は演算を指します。

`ssa` は SSA を経由する変換、`reuse_loads` はロード結果の再利用、`annotate_origins` は ASM の出自注釈を有効にします。初期値はすべて `false` です。設定値は公開一覧に残り、[命令の出自](native-encoder.ja.md)は `native_program().origins()` から調べられます。

[#682](https://github.com/Cerune-Lang/Cerune/issues/682) の検証には [公開範囲と出自の試験](../../tests/support/native_library.rs)と [C からの実行試験](../../tests/support/native_exports.rs)を使います。後者では ASM と Object をそれぞれ共有リンクし、浮動小数点のビット列、レジスタに収まらない引数、失敗時の診断と VM の一致、失敗後の再呼出しを検査します。

## SSA の最適化を一つ試す

`emit_library_with_pass` には `options.ssa = true` と試したいパスを一つ指定します。コンパイラはまず最適化前の SSA を MIR に戻し、選んだ呼出し規約で関数を公開できるか検査します。次にパスを適用し、変換後も同じ条件で検査します。たとえば `if false { print(x); }` を含む関数では、SCCP で分岐が消える前に `print` の位置で公開を拒否します。

次の例では `before` と `after` を見比べると、`2 + 3` が定数 `5` に置き換わり、引数 `x` との加算が残ることを確認できます。

```rust
use cerune_lang::{
    codegen::x86_64::{Target, library::{Abi, Options, emit_library_with_pass}},
    mir::ssa, modules,
};

let source = "pub fn offset(x: i64) -> i64 { return x + (2 + 3); }";
let compilation = modules::from_source(source).unwrap();
let mut options = Options::new(Target::X86_64UnknownLinuxGnu, Abi::Checked);
options.ssa = true;
let result = emit_library_with_pass(&compilation, &["offset"], options, ssa::Pass::ConstFold).unwrap();
let before = ssa::text::emit(&result.before).unwrap();
let pass = result.after.pass();
let after = ssa::text::emit_optimized(result.after.program(), pass).unwrap();
let manifest = result.library.export_manifest();
let record = result.after.record();
```

戻り値 `OptimizedLibrary` の `library` から、最初の例と同じ手順でヘッダーやオブジェクトを取り出せます。`pass.name()` は `ssa-const-fold-v1` です。公開一覧は従来の `cerune-native-library-v1` 形式を保つため、どの命令が変わったかを追うには、呼出し側で `manifest` と一緒に `record` の JSON を保存します。

`before`、`after` と変換記録には、公開対象に選んだ関数以外の計算や定数も含まれることがあります。共有するファイルを選ぶときは、関数名、定数とソース位置を確認してください。

Whitebase などで比較するときは、同じ引数と設定で `emit_library` を使った版も用意します。両方で生成と検査にかかった時間を記録し、共有ライブラリを読み込んだ後に関数の呼出しだけを計ります。
