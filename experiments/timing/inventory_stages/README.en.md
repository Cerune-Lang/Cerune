# Compilation and execution times for inventory queries

[日本語](README.md) · [Timing experiments](../README.en.md) · [Five ways to compute stock totals](../../../docs/design/inventory-paradigms.en.md)

How much time goes into loading the source and preparing an inventory query? How much does it take to run the bytecode once you have it? `inventory_stages` times each step using Cerune’s Rust API. Every execution checks all four answers byte for byte against the [expected output](../../../examples/inventory/expected/inventory.stdout).

## Programs and syntax profiles

Five programs process the same [six stock movements](../../../examples/inventory/stock.ceru) using a loop (`loop`), a receiver call (`receiver`), a fold (`fold`), parallel arrays (`columns`) or filtering followed by aggregation (`filter`). The [project tests](../../../examples/inventory/Cerune.test.toml) set the dynamic array limit to 96 bytes for `filter` and 0 for the other four.

The two [syntax profiles](../../../docs/design/syntax-profile.en.md) format each program as follows. The formatter uses expression bodies where the function permits one.

| CSV `profile` | `let` and `infer` | Blocks | Condition parentheses | Function bodies |
| --- | --- | --- | --- | --- |
| `braces` | Require both | Braces | Required | Blocks |
| `indent` | Omit both | Indentation | Omitted | Expressions |

The [regression tests](../../../tests/modules/inventory_paradigms.rs) can check output and overflow under all 243 settings. The timing runs use the two profiles above. They change several options together. To attribute a difference to a particular option, vary that option on its own.

## Running the benchmark

From the repository root, use a fresh directory for each run. The following commands create `target/inventory-run`.

```sh
cargo test --locked --example inventory_stages
cargo build --locked --release --example inventory_stages
bench=target/release/examples/inventory_stages
mkdir target/inventory-run
"$bench" check > target/inventory-run/counts.csv
"$bench" measure > target/inventory-run/samples.csv
"$bench" summary < target/inventory-run/samples.csv > target/inventory-run/summary.csv
"$bench" validation > target/inventory-run/validation.csv
"$bench" summary < target/inventory-run/validation.csv > target/inventory-run/check-times.csv
```

In PowerShell, you can use the [shared Cargo cache](../../../translations/CONTRIBUTING.en.md) and get the executable path from Cargo. These CSV files contain only ASCII characters. Writing them as ASCII also works with Windows PowerShell.

```powershell
$build = node scripts/cargo-cache.cjs build --locked --release --example inventory_stages --message-format=json
if ($LASTEXITCODE) { throw 'build failed' }
$bench = ($build | ForEach-Object { $_ | ConvertFrom-Json } | Where-Object {
    $_.reason -eq 'compiler-artifact' -and $_.target.name -eq 'inventory_stages' -and $_.executable
}).executable
$dir = New-Item -ItemType Directory -Path target/inventory-run -ErrorAction Stop
& $bench check | Set-Content "$dir/counts.csv" -Encoding ascii
& $bench measure | Set-Content "$dir/samples.csv" -Encoding ascii
Get-Content "$dir/samples.csv" | & $bench summary | Set-Content "$dir/summary.csv" -Encoding ascii
& $bench validation | Set-Content "$dir/validation.csv" -Encoding ascii
Get-Content "$dir/validation.csv" | & $bench summary | Set-Content "$dir/check-times.csv" -Encoding ascii
```

Check that each command exits with code 0. Keep the results alongside `git rev-parse HEAD`, any local changes, `rustc -Vv`, the build options, OS, CPU and order of runs. For a comparison between two versions, first confirm the same output with the same inputs and measuring code. Vary the order, for example A → B → B → A, to help detect an advantage from running first.

If you see “Cache in use”, let the other build or test finish before running these steps.

## Reading the results

The [driver](main.rs) creates a temporary project for each profile and checks that a second formatting pass gives the same source. Formatting, reading the list of targets, checking output and producing CSV files take place outside the timers. CI checks the results and the contents of the records. Timings depend on the machine and load.

| Command | What it measures or checks |
| --- | --- |
| [`check`](check.rs) | Validates the original SSA, verifies the transformation records and checks the output. Reports five rows after comparing the counts for both profiles. |
| [`measure`](timing.rs) | Runs 8 warm-ups and 40 measured rounds. Two profiles × 5 methods × (9 build and 8 execution stages) × 40 rounds yield 6,800 samples. Routes take turns running first. |
| [`validation`](timing.rs) | Uses `braces` and `loop`. After 10 warm-ups it measures validation alone and execution including validation for 80 rounds, for the original SSA and each of four passes. This gives 800 samples. |
| [`summary`](summary.rs) | Reads a single run from standard input. Reports the sample count and medians of the lower half, whole sample and upper half in nanoseconds. Identifies missing, duplicate or unknown entries and stops on invalid data. |

In `check`, `instructions` counts SSA instructions in the entry point and functions, excluding block terminators. `copies` counts the copy instructions removed by a pass. To count dynamic array elements initialized during execution, use the [VM array measurements](../inventory.rs). SCCP can replace a value and later remove the same instruction. `hoisted` counts moves out of loops. One instruction can move several times through nested loops.

### What each timer includes

| `kind` and `stage` | Main operations included |
| --- | --- |
| `build,load` | Check read access, load source files and standard modules, tokenize, parse, resolve names, check types and evaluate constants |
| `build,hir` | Build HIR with ownership operations from the parsed program. The current `to_ir()` repeats type analysis and constant evaluation. |
| `build,mir`, `build,ssa`, `build,vm` | Build each representation, including any checks performed during construction. Bytecode comes directly from HIR. |
| `build,ssa-…` | Apply one pass to the same original SSA, including input and output checks and recording the transformations |
| `run` | Hand the prepared program to the executor and receive its output string. This includes the pre-execution checks for MIR and SSA. |

For `total`, the summary adds up the stages **within each round** before calculating quartiles across the 40 sums. For the VM it adds `load + hir + vm + run(vm)`. For SSA after copy elimination it adds `load + hir + mir + ssa + ssa-copy-elim-v1 + run(ssa-copy-elim-v1)`. The benchmark rotates the order of the passes and the order of execution. Because other routes can run between stages, these sums can differ from the time for a single uninterrupted run. Starting the CLI and printing to the terminal fall outside the timers.

### Sample run

The table shows `braces` with `loop` on Windows x64, Ryzen 9 5950X, Rust 1.98.0, release build. All times are in milliseconds.

| Route | Median execution | Median total for build and execution | First to third quartile of totals |
| --- | ---: | ---: | ---: |
| HIR | 0.534 | 3.437 | 3.395 to 3.502 |
| MIR | 0.482 | 3.643 | 3.612 to 3.716 |
| SSA | 0.938 | 5.158 | 5.117 to 5.247 |
| Bytecode VM | 0.253 | 3.220 | 3.177 to 3.280 |
| SSA after copy elimination | 1.126 | 6.854 | 6.783 to 6.945 |

Here, removing 183 copy instructions increased execution time including validation. In `validation`, the median time for [SSA validation](../../../src/mir/ssa/validate.rs) alone was 0.607 ms for the original program and 0.916 ms after copy elimination. The validator replays the transformation from the original MIR to check instruction mappings. The two timers sample independent invocations. Isolating the time spent evaluating the program would require timing inside the executor.
