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
| [`validation`](timing.rs) | Uses `braces` with `loop`. After 15 warm-up rounds, 5 SSA programs × 3 calls × 90 measured rounds yield 1,350 samples. |
| [`summary`](summary.rs) | Reads a single run from standard input. Reports the sample count and medians of the lower half, whole sample and upper half in nanoseconds. Identifies missing, duplicate or unknown entries and stops on invalid data. |

In `check`, `instructions` counts SSA instructions in the entry point and functions, excluding block terminators. `copies` counts the copy instructions removed by a pass. To count dynamic array elements initialized during execution, use the [VM array measurements](../inventory.rs). SCCP can replace a value and later remove the same instruction. `hoisted` counts moves out of loops. One instruction can move several times through nested loops.

### What each timer in `measure` includes

The header of `samples.csv` is `round,profile,method,kind,stage,ns`. Each of the ten combinations of profile and method goes first in four of the 40 rounds. Within each combination, each of the four passes goes first ten times and each of the eight execution routes goes first five times.

| `kind` and `stage` | Main operations included |
| --- | --- |
| `build,load` | Check read access, load source files and standard modules, tokenize, parse, resolve names, check types and evaluate constants |
| `build,hir` | Build HIR with ownership operations from the parsed program. The current `to_ir()` repeats type analysis and constant evaluation. |
| `build,mir`, `build,ssa`, `build,vm` | Build each representation, including any checks performed during construction. Bytecode comes directly from HIR. |
| `build,ssa-…` | Apply one pass to the same original SSA, including input and output checks and recording the transformations |
| `run` | Hand the compiled program to the executor and receive its output string. This includes the pre-execution checks for MIR and SSA. |

For `total`, the summary adds up the stages **within each round** before calculating quartiles across the 40 sums. For the VM it adds `load + hir + vm + run(vm)`. For SSA after copy elimination it adds `load + hir + mir + ssa + ssa-copy-elim-v1 + run(ssa-copy-elim-v1)`. Because other routes can run between stages, these sums can differ from the time for a single uninterrupted run. Starting the CLI and printing to the terminal fall outside the timers.

### Timing repeated runs of validated SSA

`validation` compiles `loop` under `braces` and applies each of four passes to the original SSA. The `stage` column identifies the original program (`ssa`) or the pass (`ssa-const-fold-v1`, `ssa-copy-elim-v1`, `ssa-sccp-v1` or `ssa-licm-v1`). Before warm-up, the benchmark calls [`ssa_executor::prepare`](../../../docs/design/mir-ssa.en.md#direct-ssa-execution) once per program and keeps a reference to each validated program.

The last two commands in [Running the benchmark](#running-the-benchmark) save the individual timings in `validation.csv` and the summary in `check-times.csv`. The header of `validation.csv` is `round,stage,phase,ns`. Each round times three calls independently for every program and records the results in nanoseconds.

| `phase` | Call | What the timer includes |
| --- | --- | --- |
| `validate` | `mir::ssa::validate(program)` | [Check the original MIR and the SSA](../../../src/mir/ssa/validate.rs). For copy elimination, SCCP and LICM the validator also replays the pass from the original MIR and compares the results. |
| `run` | `ssa_executor::run(program)` | Validate the entire program on each call, run it and receive its output string. The SSA routes in `measure` use this call. |
| `prepared` | `prepared.run()` | Create a fresh heap and call frames for the validated program, run it from the entry point and receive its output string. |

The 15 warm-up rounds rotate the list of 15 calls through every starting position. The benchmark then runs each of those lists in reverse order for 15 rounds and in forward order for 15 rounds. It repeats this 30-round cycle three times in all. In recorded rounds 1 through 90, each call occupies each position six times. The benchmark checks output after the timer stops for each `run` and `prepared` call, including warm-ups.

The header of `check-times.csv` is `stage,phase,samples,q1_ns,median_ns,q3_ns`. Each of the 15 data rows gives the first quartile, median and third quartile across 90 samples for one combination of `stage` and `phase`. To see how copy elimination affects repeated execution, compare the `prepared` rows for `ssa` and `ssa-copy-elim-v1`. For the cost of a run with validation, read `run` for the same `stage`. The CLI also validates on each invocation of `run-mir <file> --ssa`.

### Validation and repeated execution measurements

We ran `loop` with the `braces` profile in a release build on Windows x64, Ryzen 9 5950X and Rust 1.98.0. Each of three invocations of `validation` produced a median of 90 samples per cell. The table reports the middle of those three medians. Each column comes from its own timer.

| SSA | Validation only (ms) | Validate and run (ms) | Run after validation (ms) |
| --- | ---: | ---: | ---: |
| `ssa` | 0.629 | 1.010 | 0.393 |
| `ssa-const-fold-v1` | 0.614 | 1.035 | 0.398 |
| `ssa-copy-elim-v1` | 0.892 | 1.240 | 0.314 |
| `ssa-sccp-v1` | 1.063 | 1.477 | 0.391 |
| `ssa-licm-v1` | 0.950 | 1.355 | 0.388 |

Removing 183 copies from the original 527 instructions reduced repeated execution time from 0.393 ms to 0.314 ms. Validation replays copy elimination to check the result, so validating on each run raised the time from 1.010 ms to 1.240 ms. All three invocations showed the same pattern.

For repeated runs of the same instructions, see [the Rust example using `prepare`](../../../docs/design/mir-ssa.en.md#direct-ssa-execution). The initial validation and optimization take place before the `prepared` timer starts. For a single run from source, use the combined build and run time from `measure`.

### Earlier measurements with the original CSV format

The table shows an earlier `measure` run of `braces` with `loop` on Windows x64, Ryzen 9 5950X, Rust 1.98.0, release build. All times are in milliseconds.

| Route | Median execution | Median total for build and execution | First to third quartile of totals |
| --- | ---: | ---: | ---: |
| HIR | 0.534 | 3.437 | 3.395 to 3.502 |
| MIR | 0.482 | 3.643 | 3.612 to 3.716 |
| SSA | 0.938 | 5.158 | 5.117 to 5.247 |
| Bytecode VM | 0.253 | 3.220 | 3.177 to 3.280 |
| SSA after copy elimination | 1.126 | 6.854 | 6.783 to 6.945 |

In this run, execution including validation took longer after removing 183 copy instructions. The [earlier `validation` command](https://github.com/Cerune-Lang/Cerune/blob/37b5f053132496b706d355e15bb6476a1bcf8b7d/experiments/timing/inventory_stages/timing.rs) timed `validate` and `run` independently for 80 rounds after 10 warm-ups. The median time for validation alone was 0.607 ms for the original program and 0.916 ms after copy elimination. Validation after copy elimination includes replaying the pass from the original MIR to check instruction mappings.

The current `summary` also accepts the 800 samples with the earlier header `round,stage,operation,ns`. The `run` and `validate` medians come from independent calls. To measure repeated execution directly, use the `prepared` phase in the current `validation` command.
