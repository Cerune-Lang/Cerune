# Cerune から C 関数を呼ぶ

[English](README.en.md) · [実行例一覧](../README.md)

[hypot.ceru](hypot.ceru) は長さ 3 と 4 を渡して `5` を表示します。実行前に、登録例の絶対パス、関数名、引数と戻り値の型を、信頼できるライブラリと照合してください。登録したコードは実行者の権限で動きます。

```sh
cerune emit-ir examples/ffi/hypot.ceru
cerune run examples/ffi/hypot.ceru --ffi-config examples/ffi/math.linux.example.json
```

上の例は [Linux x86-64](math.linux.example.json) 用です。[Windows x64](math.windows.example.json) では設定ファイルを `math.windows.example.json` に替えると、同じ宣言で UCRT の `_hypot` を呼べます。

`run-mir`、`run-mir` と `--ssa` の組合せ、`run-vm` でも同じ設定を使えます。型が一致しないと、呼出し位置で `ffi-signature-mismatch` を報告して停止します。

[dynamic.ceru](dynamic.ceru) は実行中に関数名を作り、同じ登録先に `ffi::call(name, borrow args)` で問い合わせます。上のコマンドでファイル名だけ変更すると、`Ok{}` と `F64{value: 5}` が表示されます。設定を省いた場合は `Unconfigured{}` と `Void{}` を表示して終了します。

[mixed.ceru](mixed.ceru) では[試験用ライブラリ](../../tests/fixtures/ffi/probe.c)を使い、整数と浮動小数点数の受渡しと呼出し回数を確認します。[登録方法と試験手順](../../docs/design/c-ffi.ja.md)を参照してください。

[bytes.ceru](bytes.ceru) は4バイトの成功と2バイト処理後の失敗を比較します。[2通りの出力領域と解放の記録](../../docs/design/c-ffi-bytes.ja.md)を確認できます。

## OS からプロセス ID を取得する（開発版）

[Windows](pid_windows.ceru) は `kernel32::GetCurrentProcessId`、[Linux と macOS](pid_posix.ceru) は `posix::getpid` を使います。次の表からホストに合う行を選び、登録表のパスが手元のシステムライブラリを指していることを確認してください。

| ホスト | 登録したアプリ | 登録表 | 戻り値 |
|---|---|---|---|
| Windows x64 | `pid-windows` | [pid.windows.example.json](pid.windows.example.json) | `u32` |
| Linux x86-64、glibc | `pid-posix` | [pid.linux.example.json](pid.linux.example.json) | `i32` |
| macOS Apple Silicon | `pid-posix` | [pid.macos.example.json](pid.macos.example.json) | `i32` |

Windows で次のコマンドを実行すると、実行中の Cerune のプロセス ID が1行表示されます。起動ごとに OS が番号を割り当てます。

```sh
cerune run examples/ffi/pid_windows.ceru --ffi-config examples/ffi/pid.windows.example.json
```

Linux でプロジェクトから呼ぶ場合は、計画の `ffi-target` が `posix::getpid` であることを確かめ、`<SHA-256>` に表示された `permissions-sha256` の値を入れます。macOS では登録表を `pid.macos.example.json` に替えます。

```sh
cerune project plan pid-posix --manifest examples/ffi/Cerune.toml
cerune project run pid-posix --manifest examples/ffi/Cerune.toml --allow-read examples/ffi --route vm --permissions-sha256 "<SHA-256>" --ffi-config examples/ffi/pid.linux.example.json
```

`--route` に `hir`、`mir`、`ssa` も指定できます。実行経路の指定は `--ffi-config` の前に置きます。[登録名と実際に呼ぶ関数の対応](../../docs/design/c-ffi.ja.md)も参照してください。

## プロジェクトから呼ぶ

[triangle](Cerune.toml) も同じ関数で斜辺を求めます。計画に出る登録名が [hypot だけ](Cerune.permissions.toml)であることを確認し、2行目の `<SHA-256>` を、表示された `permissions-sha256` の値に置き換えます。

```sh
cerune project plan triangle --manifest examples/ffi/Cerune.toml
cerune project run triangle --manifest examples/ffi/Cerune.toml --allow-read examples/ffi --permissions-sha256 "<SHA-256>" --ffi-config examples/ffi/math.linux.example.json
```

Windows x64 では上と同じく登録表を `math.windows.example.json` に替えます。登録名はどちらも `hypot`、出力は `5` です。

配布試験では同じプロジェクトの `probe` で [mixed.ceru](mixed.ceru) を実行します。試験用ライブラリの登録のうち、`count_calls`、`mixed`、`mark` だけを申告し、出力をファイル指定の実行と照合します。
