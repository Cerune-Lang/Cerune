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

Use the exact compiled name. Resolution reports missing and ambiguous names, parameters other than `f64` and returns other than `f64` or `void`. The IR resolver accepts source functions with bodies. The host chooses which functions to expose.

`ResolvedFunction` keeps the function index with its program. Preparation includes MIR and SSA generation, validation and the selected [SSA pass](compiler-roadmap.en.md). For benchmarks such as Whitebase, finish preparation before timing repeated `invoke_function` calls. Each measurement includes argument conversion, execution state setup, the function body, return values and output collection.

## Checking results

Inspect `return_value()` and `output()` on success or `runtime_failure()` and `output()` on failure. A `void` call returns `None`. Supported runtime failures carry a reason, NodeId and source span. An incorrect argument count fails before the function runs. Each invocation starts with fresh state and output.

Run `cargo run --example host_calls -- target/host-calls` to check [step and checked](../../examples/host_calls/math.ceru) across five variants. The example compares the updated position and the failure record when converting 1.5 to an integer. This API has no parameters for granting file or foreign function access.
