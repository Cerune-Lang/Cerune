# Calling Cerune functions from Rust

[日本語](vm-embedding.ja.md) · [Implementation](../../src/embedding.rs) · [WAT calls](typed-host-calls.en.md)

Choose the function and executor once before calling a calculation repeatedly. Each call starts in the selected function and skips top-level statements and any other `main`.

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

## Preparation and measurement

| Host input | Resolver | Executor |
| --- | --- | --- |
| `Arc<ir::Program>` | `resolve_ir_function` | Choose `IrRoute::Hir`, `Mir`, `Ssa`, `SsaConstFoldV1`, `SsaCopyElimV1`, `SsaSccpV1` or `SsaLicmV1` |
| `Arc<BytecodeProgram>` | `resolve_function` | VM |

The host selects a function by its exact compiled name. Both resolvers require a unique name, a body and supported parameter and result types. Selecting an `extern "C"` declaration or a generated helper returns `UnsupportedFunction`.

`parameter_types()` lists parameters in declaration order. `return_type()` gives the result type, or `None` for `void`.

| Cerune type | Rust argument examples |
| --- | --- |
| `bool` | `HostValue::Bool(true)` |
| Signed and unsigned 8, 16, 32 and 64-bit integers | `HostValue::I8(-1)`, `HostValue::U64(u64::MAX)` |
| `f32`, `f64` | `HostValue::F32(0.5)`, `HostValue::F64(0.5)` |

[Saved programs](owned-routes.en.md) accept all integer widths, `f32`, `f64` and `bool` in the types declared by each function.

`ResolvedFunction` keeps the function index with its program. Preparation includes MIR and SSA generation, validation and the selected [SSA pass](compiler-roadmap.en.md). For benchmarks such as Whitebase, finish preparation before timing repeated `invoke_function` calls. Each measurement includes argument conversion, execution state setup, the function body, return values and output collection.

## Checking results

`invoke_function` checks the argument count and types before entry. Passing `HostValue::U64(1)` to an `i64` parameter produces `InvalidArgumentType` with the zero-based argument index, expected type and actual type. Output is still empty at this point.

Inspect `return_value()` and `output()` on success or `runtime_failure()` and `output()` on failure. A `void` call returns `None`. Supported runtime failures carry a reason, NodeId and source span. Each invocation starts with fresh state and output.

Run `cargo run --example host_calls -- target/host-calls` to check [step and checked](../../examples/host_calls/math.ceru) across eight variants. The example compares the updated position and the failure record when converting 1.5 to an integer. This API has no parameters for granting file or foreign function access.
