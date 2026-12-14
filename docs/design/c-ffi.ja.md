# 登録した C 関数を呼ぶ

[English](c-ffi.en.md) · [標準モジュールと外部関数](runtime-roadmap.ja.md)

[C 関数の呼出し例](../../examples/ffi/README.md)のうち、静的宣言の2例はファイル指定と `project run` で試せます。HIR・MIR・SSA・VM は `--ffi-config` の[登録表](../../src/runtime/ffi.rs)を使います。生成経路は未対応の宣言や呼出しの位置を示します。

```text
静的  extern "C" fn mixed(...) -> f64; ─ 宣言と引数 ──┐
動的  std:ffi                          ─ 名前と型付きの値 ┴→ 許可と型を照合
                                                              ↓
                                      呼出し位置 ← 結果 ← C 関数を1回呼ぶ
```

静的な呼出しではコンパイル時に宣言と引数を照合し、実行時に戻り値を含む宣言全体を登録内容と照合します。動的な呼出しでは実行時に名前を検索し、引数の型を順に照合します。戻り値の型は登録内容から取得し、呼出しに失敗した場合は呼出し元が結果を受け取ります。どちらも対象環境の C 呼出し規約を使います。

## 動的な呼出し

[std:ffi](../../src/standard/ffi.ceru) の `ffi::call(name, borrow args)` は、選択した範囲の要素を順に検査して `Outcome` を返します。引数の各要素に `Value::U64` などの型を指定します。引数に `Void` を渡すと型違いになります。

| status | value と次の処理 |
| --- | --- |
| `Ok` | 登録型の値。C の void 関数では `Void` |
| `Unconfigured`、`Unregistered`、`PermissionDenied` | 設定なし、名前なし、権限不足。別の登録先を選択できる |
| `SignatureMismatch` | 引数の個数か型が不一致。型と順番を確認する |
| `LoadFailed`、`MissingSymbol` | ライブラリかシンボルを取得できない。実行者が登録を点検する |

失敗時の `value` は `Void` です。成功かどうかは `status` で判断します。`--trace` で両方式の `ffi` 行に登録番号、引数の個数、成否と呼出し位置を記録します。登録番号は設定の先頭を 0 とし、名前が見つからない場合は `null` です。

## プロジェクトで呼べる関数を確認する

```text
アプリの申告    ffi-targets = ["hypot"]        ┐
                                              ├→ 登録名 hypot を許可 → 型の照合 → 呼出し
実行者の登録表  hypot → ucrtbase.dll の _hypot ┘
                other → 別の関数                 → 申告にないため拒否
```

1. [アプリの設定](../../examples/ffi/Cerune.toml)で `run-permissions = true` を選び、[申告書](../../examples/ffi/Cerune.permissions.toml)の `[run.triangle]` に登録名を列挙します。各名前は UTF-8 で 1〜256 バイトとし、制御文字と重複を除きます。
2. [実行手順](../../examples/ffi/README.md)の `project plan` で名前と SHA-256 を確認します。この値が指すのは申告書全体です。ソースの固定には `--source-sha256` が使えます。ライブラリ、シンボル、型、解放関数は実行者が確認して登録します。
3. 起動ごとに `--permissions-sha256` と `--ffi-config` を渡します。保存済みのファイル許可はファイル操作専用です。読み込んだモジュールの呼出しにも起動したアプリの申告が適用されます。

登録表にだけある名前はライブラリを開く前に拒否します。静的宣言は `ffi-permission-denied` で停止し、`ffi::call` と `ffi::call_bytes` は `PermissionDenied` を返します。登録番号は元の表の位置を保ちます。[権限試験](../../tests/modules/project_permissions.rs)では同じシンボルへの別名と、未登録の名前も試します。

## 登録例

```json
{
  "schema": "cerune-ffi-v1",
  "functions": [{
    "name": "mixed",
    "library": "/opt/example/libprobe.so",
    "symbol": "mixed",
    "abi": "C",
    "parameters": ["i8", "u16", "i32", "u64", "f32", "f64"],
    "result": "f64"
  }]
}
```

実行者は信頼できるライブラリの絶対パスを指定し、ヘッダーにある宣言、依存先、初期化と終了処理を確認します。シンボル検索で得られるのは関数のアドレスです。ランタイムは登録された宣言を基準に Cerune の型を照合します。登録した型が実物と違うとプロセスが異常終了する危険があります。C コードにはプロセスと同じ権限があり、引数の型が表せる全範囲を処理できる関数を登録する必要があります。

実行者は登録名ごとに利用を制限できます。名前の重複、未知の型、相対パス、対応外の呼出し規約があると設定全体を拒否します。許可、引数の数、型を照合してからライブラリを読み込み、登録表を破棄するときに解放します。読取り専用の記録には、判明した登録番号、引数の数、成否、NodeId、Span を残します。引数と戻り値の内容は記録の対象外です。

## 試験方法

```sh
cargo test --locked --lib runtime::ffi::
cargo test --locked --test modules ffi::
```

試験では `CERUNE_TEST_CC`（既定は Windows が clang、Unix が cc）で [C ライブラリ](../../tests/fixtures/ffi/probe.c)を作ります。`mixed` に `-1, 4, -2, 6, 0.25, 0.5` を渡すと `7.75` が返ります。どちらの呼出しでもカウンタは1回増えます。記録を2回読んでも同じ回数を確認できます。

現在の試作は符号付き・符号なしの8、16、32、64ビット整数と f32、f64 を固定個数で最大64個受け取ります。戻り値には void も指定できます。[バイト列を渡す例](c-ffi-bytes.ja.md)では、処理済みの長さと解放結果を照合します。[Repolarium](https://github.com/Cerune-Lang/Repolarium/pull/2) では小さな C 関数で libgit2 のハンドルを管理し、読み取った状態を Git CLI と照合します。
