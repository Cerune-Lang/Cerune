# Calling a registered C function

[日本語](c-ffi.ja.md) · [Runtime plan](runtime-roadmap.en.md)

The [example](../../examples/ffi/README.en.md) calls an `extern "C"` declaration from HIR, MIR, SSA and VM. The planned `std:ffi` module will use the [same registry](../../src/runtime/ffi.rs).

```text
Static   extern "C" fn mixed(...) -> f64; ─ declaration + values ┐
Dynamic  std:ffi                          ─ name + typed values ┴─ permission and type checks
                                                                    ↓
                                        source location ← result ← C symbol (one call)
```

A static call checks the declaration during compilation and compares the full signature at execution. A dynamic call looks up the name at execution, compares the argument types in order and gets the result type from the registration. The caller will receive a value for a dynamic failure. Both use the platform C calling convention.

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

The scalar prototype accepts up to 64 fixed arguments using signed and unsigned integers of 8, 16, 32 or 64 bits, plus f32 and f64. Results may also be void. Next checks cover byte transfers, partial failure and resource release. Repolarium will manage libgit2 handles in a small C adapter and compare read-only status with Git CLI.
