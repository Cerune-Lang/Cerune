# Rust から Cerune の関数を呼ぶ

[English](vm-embedding.en.md) · [実装](../../src/embedding.rs) · [WAT からの呼出し](typed-host-calls.ja.md)

Rust で同じ計算を何度も呼ぶときは、最初に関数名と実行方法を選びます。呼出しは指定した関数から始まり、トップレベル文や別の `main` は実行されません。

```rust
use cerune_lang::{compile_to_ir, embedding::{HostValue, IrRoute, resolve_ir_function, invoke_function}};
use std::sync::Arc;

let program = Arc::new(compile_to_ir(
    "fn add(a:f64,b:f64)->f64 { return a+b; }"
).unwrap());
let add = resolve_ir_function(program, "add", IrRoute::Mir).unwrap();
for x in [1.0, 3.5] {
    let result = invoke_function(&add, &[HostValue::F64(x), HostValue::F64(2.0)]).unwrap();
    assert_eq!(result.return_value(), Some(&HostValue::F64(x + 2.0)));
}
```

## 準備と計測

| ホストで準備するもの | 関数を選ぶ API | 呼出し時に使うもの |
| --- | --- | --- |
| `Arc<ir::Program>` | `resolve_ir_function` | `IrRoute::Hir`、`Mir`、`Ssa`、`SsaConstFoldV1`、`SsaCopyElimV1`、`SsaSccpV1`、`SsaLicmV1` から選んだ実行器 |
| `Arc<BytecodeProgram>` | `resolve_function` | VM |

関数名はコンパイル後の名前を完全一致で指定します。同名候補が複数ある場合、引数が `f64` 以外の場合、戻り値が `f64` または `void` 以外の場合は準備時に理由を返します。IR からはソースに本体のある関数を選べます。公開する関数を選ぶのはホストです。

`ResolvedFunction` はプログラムと関数番号を一緒に保持します。MIR・SSA の生成と検査、指定した [SSA の変換](compiler-roadmap.ja.md)は準備中に完了します。Whitebase などで測るときはここで準備を終え、`invoke_function` を繰り返します。各回の時間に引数の変換、実行用の領域の準備、関数の実行、戻り値や出力の受取りが含まれます。

## 結果を確かめる

成功時は `return_value()` と `output()`、失敗時は `runtime_failure()` と `output()` を確認します。`void` の戻り値は `None` です。実行時の停止には理由、NodeId、ソース範囲が付くものがあります。引数の個数が違う場合は関数を呼ぶ前にエラーを返します。各回の出力と実行用の領域は呼出しごとに初期化します。

`cargo run --example host_calls -- target/host-calls` で [step と checked](../../examples/host_calls/math.ceru) を 5 通りで試せます。位置の更新結果と、1.5 を整数に変換できないときの停止記録を照合します。外部の C 関数やファイルを使う権限はこの API から指定できません。
