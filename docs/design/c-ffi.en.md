# Calling a registered C function

[日本語](c-ffi.ja.md) · [Runtime plan](runtime-roadmap.en.md)

Run [the examples](../../examples/ffi/README.en.md) by file. Both static examples also support `project run`. HIR, MIR, SSA and VM share the [registry](../../src/runtime/ffi.rs) supplied by `--ffi-config`. Compiled routes report the locations of unsupported declarations or calls.

```text
Static   extern "C" fn mixed(...) -> f64; ─ declaration + values ┐
Dynamic  std:ffi                          ─ name + typed values ┴─ permission and type checks
                                                                    ↓
                                        source location ← result ← C symbol (one call)
```

A static call checks the declaration during compilation and compares the full signature at execution. A dynamic call looks up the name at execution, compares the argument types in order and gets the result type from the registration. The caller receives a value for a dynamic failure. Both use the platform C calling convention.

## Dynamic calls

[std:ffi](../../src/standard/ffi.ceru) checks the selected slice in order and returns an `Outcome` from `ffi::call(name, borrow args)`. Each argument carries a type such as `Value::U64`. Passing `Void` as an argument gives a signature mismatch.

| status | value and next step |
| --- | --- |
| `Ok` | Registered result or `Void` for C void |
| `Unconfigured`, `Unregistered`, `PermissionDenied` | Missing configuration, unknown name or denied grant. The program can select another name. |
| `SignatureMismatch` | Check argument count, order and types. |
| `LoadFailed`, `MissingSymbol` | The operator should check the library or symbol. |

Check `status` to distinguish success from failure. Every failure carries `Void`. The `ffi` rows in `--trace` include registration index, argument count, outcome and call site for both forms. Indices start at zero in configuration order. An unknown name has index `null`.

## Check which functions an application can call

```text
Application    ffi-targets = ["hypot"]         ┐
                                               ├→ allow hypot → check types → call
Operator       hypot → _hypot in ucrtbase.dll  ┘
               other → another function          → denied because the app omitted it
```

1. Set `run-permissions = true` in the [manifest](../../examples/ffi/Cerune.toml). List registration names under `[run.triangle]` in the [policy](../../examples/ffi/Cerune.permissions.toml). Use distinct names of 1–256 UTF-8 bytes without control characters.
2. Review the names and SHA-256 with [project plan](../../examples/ffi/README.en.md). This digest covers the entire policy. Use `--source-sha256` to pin the source. The operator verifies and registers libraries, symbols, prototypes and release functions.
3. Supply `--permissions-sha256` and `--ffi-config` on each run. Saved file grants cover files only. Imported modules use the application's permissions.

A name present only in the registry is denied before opening the library. Static calls stop with `ffi-permission-denied`. Both `ffi::call` and `ffi::call_bytes` return `PermissionDenied`. Binding numbers keep their positions in the original registry. [Tests](../../tests/modules/project_permissions.rs) cover aliases of the same symbol and missing names.

## Example registration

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

Replace the example path with the absolute path to a trusted library. The operator checks its headers, dependencies, initialization and cleanup. A symbol lookup supplies an address. The runtime compares Cerune types with the registered prototype. A wrong prototype in the registration can crash the process. C code runs with the process's permissions. Only register functions that can accept the full range of each argument.

The host can restrict the registered names further. A duplicate name, invalid type, relative path or unsupported ABI rejects the whole configuration. The runtime checks permission, arity and types before loading code. A library stays loaded until the registry is dropped. Each call records the registration index if known, argument count, success or error, NodeId and Span. The read-only report omits argument and return values.

## Try the runtime

```sh
cargo test --locked --lib runtime::ffi::
cargo test --locked --test modules ffi::
```

The test builds [a C library](../../tests/fixtures/ffi/probe.c) with `CERUNE_TEST_CC` (default clang on Windows, cc on Unix). Passing `-1, 4, -2, 6, 0.25, 0.5` to `mixed` gives `7.75`. Both call forms increment the same counter once. Reading the report twice preserves the count.

The scalar prototype accepts up to 64 fixed arguments using signed and unsigned integers of 8, 16, 32 or 64 bits, plus f32 and f64. Results may also be void. See [passing bytes to C](c-ffi-bytes.en.md) for partial results and release tracking. [Repolarium](https://github.com/Cerune-Lang/Repolarium/pull/2) manages libgit2 handles in a small C adapter and compares read-only status with the Git CLI.
