# Compute a hypotenuse with C hypot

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
