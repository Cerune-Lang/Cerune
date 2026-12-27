# Calling a registered C function

[日本語](c-ffi.ja.md) · [Runtime plan](runtime-roadmap.en.md)

Run [the examples](../../examples/ffi/README.en.md) by file. The static examples also support `project run`. HIR, MIR, SSA and VM share the [registry](../../src/runtime/ffi.rs) supplied by `--ffi-config`. Compiled routes report the locations of unsupported declarations or calls.

```text
Static   extern "C" fn mixed(...) -> f64; ─ declaration + values ┐
Dynamic  std:ffi                          ─ name + typed values ┴─ permission and type checks
                                                                    ↓
                                        source location ← result ← C symbol (one call)
```

A static call checks the declaration during compilation and compares the full signature at execution. A dynamic call looks up the name at execution, compares the argument types in order and gets the result type from the registration. The caller receives a value for a dynamic failure. Both use the platform C calling convention.

## Map an OS function to a registration (development compiler)

The [Windows example](../../examples/ffi/pid_windows.ceru) makes one call.

| Step | Name and signature |
|---|---|
| Declare `extern "C" from "kernel32"` in the source | `fn GetCurrentProcessId() -> u32;` |
| [Request access in the project](../../examples/ffi/Cerune.permissions.toml) | `kernel32::GetCurrentProcessId` |
| [Supply the host registration](../../examples/ffi/pid.windows.example.json) | Absolute system DLL path, [GetCurrentProcessId](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-getcurrentprocessid), zero parameters and a [DWORD](https://learn.microsoft.com/en-us/windows/win32/winprog/windows-data-types) result |
| Execute on HIR, MIR, SSA or VM | Check permission for the full name and verify the signature before the call |

`kernel32` forms part of the registration name. The loader uses the absolute path in the registry. An import alias preserves that registration name. [Permission tests](../../tests/modules/project_ffi.rs) cover grants for the bare function name and for a different registration.

This example relies on the [Windows x64 calling convention](https://learn.microsoft.com/en-us/cpp/cpp/stdcall?view=msvc-170). The [POSIX example](../../examples/ffi/pid_posix.ceru) declares the `pid_t` returned by `getpid` as `i32` for [glibc on Linux x86-64](https://raw.githubusercontent.com/bminor/glibc/master/sysdeps/unix/sysv/linux/x86/bits/typesizes.h) and [macOS](https://github.com/apple-oss-distributions/xnu/blob/main/bsd/sys/_types.h). Check width, signedness and calling convention against the headers for each new OS or CPU.

The [execution test](../../tests/modules/ffi.rs) compares each child’s output with the ID the OS assigned to that process. Across routes it compares the source location, registration index, call count and outcome.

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

A name present only in the registry is denied before opening the library. Static calls stop with `ffi-permission-denied`. Both `ffi::call` and `ffi::call_bytes` return `PermissionDenied`. Binding numbers keep their positions in the original registry. [Tests](../../tests/modules/project_ffi.rs) cover aliases of the same symbol and missing names.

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

## Receive two presses and a close from C

A Rust host can give a trusted C adapter a [callback and token](../../src/runtime/ffi/abi/cerune_ffi_notify_v1.h). Send 1 on each button press and 0 on close. The [on_event function](../../experiments/host_calls/presses.ceru) prints the final count of 2.

```text
C producer         1        1        0
                   ↓        ↓        ↓
Accepted          #1       #2       #3
                   ↓        ↓        ↓
Rust receives →   add      add      print
Cerune result     0 → 1    1 → 2    2
```

1. Call `cerune_lang::runtime::ffi::notifications::Subscription::open(3)` to reserve three slots. Capacity ranges from 1 to 65,536. Pass the function and token from `endpoint()` together. The token identifies the destination.
2. C sends one signed 64-bit integer with `notify(token, value)`. The status is 0 for accepted, 1 for unknown or closed, 2 for full, or 3 for sequence exhaustion. A full queue retains the earlier values. Concurrent producers acquire a mutex that determines acceptance order. This function is unsuitable for signal handlers.
3. Once control returns from C, the host calls `try_recv()` on its chosen thread to take one sequence number and value, or `None` if empty. The host can now run [invoke_function](vm-embedding.en.md). Reading `counts()` reports accepted, pending and rejected-full counts. Recording payloads for replay is the host's choice.
4. Call `close()` to stop admission and discard the reported `pending` events. Late calls with the old token return 1. Unregister on the C side and wait for every producer to finish before unloading the library. See the lifetime guidance for [asynchronous callbacks in Rust](https://doc.rust-lang.org/nomicon/ffi.html#asynchronous-callbacks).

The [test](../../src/runtime/ffi/notification_tests.rs) collects one sequence from C and replays those three events on HIR, MIR, SSA, four SSA passes and VM. It also compares the location of a failing addition. This API belongs to the embedding host. The CLI's `--ffi-config` still selects functions that Cerune calls in C.

## Try the runtime

```sh
cargo test --locked --lib runtime::ffi::
cargo test --locked --test modules ffi::
```

If the process ID test cannot find `libc.so.6` on Linux, set `CERUNE_TEST_LIBC` to the absolute path of your system’s `libc.so.6` and rerun the test. Only the test code reads this variable.

The test builds [a C library](../../tests/fixtures/ffi/probe.c) with `CERUNE_TEST_CC` (default clang on Windows, cc on Unix). Passing `-1, 4, -2, 6, 0.25, 0.5` to `mixed` gives `7.75`. Both call forms increment the same counter once. Reading the report twice preserves the count.

The scalar prototype accepts up to 64 fixed arguments using signed and unsigned integers of 8, 16, 32 or 64 bits, plus f32 and f64. Results may also be void. See [passing bytes to C](c-ffi-bytes.en.md) for partial results and release tracking. [Repolarium](https://github.com/Cerune-Lang/Repolarium/pull/2) manages libgit2 handles in a small C adapter and compares read-only status with the Git CLI.
