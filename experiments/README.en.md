# Choosing an experiment

[日本語](README.md) · [Examples](../examples/README.en.md) · [Development status](../docs/design/development-status.en.md)

Does a saved program print the same results as the source? Try this with Cerune v0.12.0 from the repository root. Choose a fresh output filename.

```sh
cerune run experiments/images/triangular.ceru
cerune build vm experiments/images/triangular.ceru --include-sources -o sum.vm.json
cerune run-image vm sum.vm.json
```

Both runs print `0` for an empty loop, then `55` for the sum from 1 to 10. The saved file includes the full source. Check its contents before sharing.

## Execution and measurement

| Experiment | What to check |
| --- | --- |
| [images](images/) | Reload [saved IR and bytecode](../docs/design/owned-routes.en.md) and follow value copies, output and failure locations |
| [ssa](ssa/README.en.md) | Keep the original MIR and compare branches and execution after SSA conversion using the Rust API |
| [timing](timing/README.en.md) | Time compilation and execution with different syntax profiles and [inventory queries](timing/inventory_stages/README.en.md). Compare array storage and string operations. |
| [call_depth](call_depth/README.en.md) | Measure stack use on each route at the same function call depth |
| [gui](gui/README.en.md) | Apply input and inspect changes in six interfaces from related projects |

## Other programs and operating systems

| Experiment | What to check |
| --- | --- |
| [containers](containers/README.en.md) | Compare startup, FFI, generated files and output after relinking on Ubuntu, Debian and Alpine |
| [host_calls](host_calls/README.en.md) | Call Native functions from C and compare arguments, results and failures across VM and WAT calls |
| [wat_host](wat_host/README.en.md) | Use files, standard streams, child processes and TCP from generated Wasm |
| [subprocess](subprocess/README.en.md) | Test arguments, simultaneous input and output, deadlines and descendant cleanup on Windows and Linux |
| [sqlite](sqlite/native_abi.rs) | Examine how generated code passes arguments to SQLite on Windows and Linux |

The SQLite probe writes `calls.s` and `calls.o` to a new directory. Use `x86_64-pc-windows-msvc` for Windows. The [SQLite guide](../docs/design/sqlite.en.md) shows how to update a database.

```sh
cargo run --locked --example sqlite_native_abi -- x86_64-unknown-linux-gnu sqlite-calls
```

## Rules and results

| Experiment | What to check |
| --- | --- |
| [k](k/README.en.md) | Trace when short-circuit evaluation visits the right operand and where execution resumes in a loop |
| [lean](lean/README.en.md) | Compare four functions in HIR, MIR, SSA and MIR reconstructed from SSA with their Lean models |

See [Lean and K verification](../docs/design/lean-k-verification.en.md) for the expressions covered and how to compare them. [`.gitattributes`](../.gitattributes) excludes verification files and helpers from GitHub language statistics while keeping their diffs available for review.
