# Call C functions from Cerune

[日本語](README.md) · [Examples](../README.en.md)

[hypot.ceru](hypot.ceru) passes lengths 3 and 4 and prints `5`. Before running it, check the absolute path, symbol and exact parameter and return types against a trusted library. Registered code runs with your process permissions.

```sh
cerune emit-ir examples/ffi/hypot.ceru
cerune run examples/ffi/hypot.ceru --ffi-config examples/ffi/math.linux.example.json
```

This example uses [Linux x86-64](math.linux.example.json). On [Windows x64](math.windows.example.json), select `math.windows.example.json` to call UCRT’s `_hypot` through the same declaration.

Use the same configuration with `run-mir`, `run-mir` with `--ssa`, or `run-vm`. A type mismatch stops execution with `ffi-signature-mismatch` at the call site.

[dynamic.ceru](dynamic.ceru) builds the name at runtime and calls the same registration with `ffi::call(name, borrow args)`. Substitute that source file in the command above for `Ok{}` and `F64{value: 5}`. Omit the configuration for `Unconfigured{}` and `Void{}`.

[mixed.ceru](mixed.ceru) checks integers, floats and call counts using the [test library](../../tests/fixtures/ffi/probe.c). See [registration and testing](../../docs/design/c-ffi.en.md).

[bytes.ceru](bytes.ceru) compares four-byte success with failure after two bytes. See [the two output ownership modes and release records](../../docs/design/c-ffi-bytes.en.md).

## Ask the OS for the process ID (development compiler)

[Windows](pid_windows.ceru) uses `kernel32::GetCurrentProcessId`. [Linux and macOS](pid_posix.ceru) use `posix::getpid`. Choose a row for your host and verify that the registration points to your system library.

| Host | Application | Registration | Result |
|---|---|---|---|
| Windows x64 | `pid-windows` | [pid.windows.example.json](pid.windows.example.json) | `u32` |
| Linux x86-64 with glibc | `pid-posix` | [pid.linux.example.json](pid.linux.example.json) | `i32` |
| macOS on Apple Silicon | `pid-posix` | [pid.macos.example.json](pid.macos.example.json) | `i32` |

On Windows this command prints the ID of the running Cerune process. The OS assigns an ID at each launch.

```sh
cerune run examples/ffi/pid_windows.ceru --ffi-config examples/ffi/pid.windows.example.json
```

To run the Linux project, check that `ffi-target` in the plan is `posix::getpid` and substitute the displayed `permissions-sha256` for `<SHA-256>`. Use `pid.macos.example.json` on macOS.

```sh
cerune project plan pid-posix --manifest examples/ffi/Cerune.toml
cerune project run pid-posix --manifest examples/ffi/Cerune.toml --allow-read examples/ffi --route vm --permissions-sha256 "<SHA-256>" --ffi-config examples/ffi/pid.linux.example.json
```

You can also select `hir`, `mir` or `ssa`. Place `--route` before `--ffi-config`. See [how the registry selects a function](../../docs/design/c-ffi.en.md).

## Run as a project

[triangle](Cerune.toml) uses the same function. Check that the plan requests [only hypot](Cerune.permissions.toml). Replace `<SHA-256>` in the second command with the displayed `permissions-sha256` value.

```sh
cerune project plan triangle --manifest examples/ffi/Cerune.toml
cerune project run triangle --manifest examples/ffi/Cerune.toml --allow-read examples/ffi --permissions-sha256 "<SHA-256>" --ffi-config examples/ffi/math.linux.example.json
```

On Windows x64, use `math.windows.example.json` as above. Both platforms use the registration name `hypot` and print `5`.

The archive test runs [mixed.ceru](mixed.ceru) as the `probe` target in this project. It requests only `count_calls`, `mixed` and `mark` from the test registry and compares the output with the single-file run.
