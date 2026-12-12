# C とバイト列を受け渡す

[English](c-ffi-bytes.en.md) · [C 関数の登録](c-ffi.ja.md) · [C の宣言](../../src/runtime/ffi/abi/cerune_ffi_bytes_v1.h)

[実行例](../../examples/ffi/bytes.ceru) は配列の中央から `00 FF 0D 0A` を渡し、出力を最大4バイト受け取ります。

```ceru
result: = ffi::call_bytes(name, borrow data, 4u64);
```

## 誰がいつ解放するか

| 登録する ABI | C の呼出し中 | C から戻った後 |
| --- | --- | --- |
| `cerune-buffer-v1` | Cerune が用意した出力先へ C が書く | Cerune が報告された範囲を配列に移し、一時領域を解放する |
| `cerune-owned-v1` | C が出力領域を確保してポインタを渡す | Cerune が報告された範囲をコピーし、登録済みの解放関数に元のポインタを1回渡す |

両方式で入力は呼出し中だけ読めます。C は渡されたポインタを保存せず、出力上限を守る必要があります。実行者は C コードと実際の宣言を確認してください。C はプロセスのメモリに直接アクセスできます。

Cerune は呼出し前に結果の配列を上限分だけ予約します。4バイトなら配列の使用量は32バイトです。入力の選択範囲と出力上限に対応する連続した転送領域も使います。C 側の確保量は C ライブラリが管理します。

C が返したポインタが非 NULL なら、失敗時、出力0バイト、長さの誤報でも解放関数を呼びます。解放関数はエラーを返す場合も所有権を引き取ります。再度呼ぶと二重解放になるため、Cerune は戻り値を記録して処理を終えます。解放関数が見つからない場合は、出力を確保する関数の呼出し前に `MissingSymbol` が返ります。

## 結果と観測

`ByteOutcome` の `called` と `release_called` は、各関数から戻った場合に真になります。`code` と `release_code` は各戻り値です。未実行時の値は0です。`owner` は登録方式を表し、実際に C の出力を受け取ったかどうかは `release_called` で確認できます。

| status | 読み方 |
| --- | --- |
| `Ok` | C が成功を報告した。処理済みの入力は `processed` バイト |
| `CallFailed` | C が0以外を返した。途中までの出力も有効な長さなら `bytes` に残る |
| `InvalidResult` | 処理数が入力を超えた、出力数が上限を超えた、または正の出力数で NULL が返った。`bytes` は空 |
| `ReleaseFailed` | 処理成功後に解放関数がエラーを報告した。処理も失敗した場合は処理の失敗を優先し、両方のコードを保持する |

登録と権限の失敗には[数値の呼出し](c-ffi.ja.md)と同じ状態を使います。`--trace` の `ffi-bytes` 行には呼出し位置、登録番号、所有者、入力長、出力上限、C が報告した `processed` と `written`、配列に渡した `copied`、各戻り値を残します。未実行のコードは JSON の `null` です。入力本文、出力本文、登録した `context` とポインタは記録対象から外します。C 内部のハンドルや実メモリの解放は、ライブラリ側の計測で検証します。

## 登録例

信頼できるライブラリの絶対パスを指定します。`context` は実行者が決めた UTF-8 文字列で、末尾に NUL を付けて C に渡します。省略時は空文字列です。

```json
{
  "schema": "cerune-ffi-v1",
  "functions": [
    {"name":"full","library":"/opt/example/libprobe.so","symbol":"copy_buffer","abi":"cerune-buffer-v1"},
    {"name":"partial","library":"/opt/example/libprobe.so","symbol":"copy_owned","abi":"cerune-owned-v1","release":"release_output","context":"partial"}
  ]
}
```
