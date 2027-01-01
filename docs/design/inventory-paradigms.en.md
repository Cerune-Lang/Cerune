# Five ways to total the same six stock movements

[日本語](inventory-paradigms.ja.md) · [Maps and sets](collection-map-set.en.md) · [Array transformations and aggregation](collection-transform.en.md) · [Roadmap](language-roadmap.en.md)

In the **v0.14.0 development examples**, warehouses 11 and 12 both have a net change of zero. Which one received a delivery? Read the [shared input](../../examples/inventory/stock.ceru) in arrival order. A positive change means goods came in, and a negative change means goods went out.

| Movement number | 1 | 2 | 3 | 4 | 5 | 6 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Warehouse `IDS` | 10 | 4 | 12 | 10 | 12 | 10 |
| Change `CHANGES` | +4 | +1 | +2 | −3 | −2 | +8 |

Warehouse 11 has no records. For warehouse 12, the third and fifth movements cancel out. The `Total` record holds both the number of movements `rows` and the sum of changes `net`. Test `rows > 0` to tell whether the warehouse has any records.

## Check the answers

Run these commands from the Cerune repository root. The first runs the loop. The second runs [five apps](../../examples/inventory/Cerune.toml) on HIR, MIR, SSA and the VM. The [test manifest](../../examples/inventory/Cerune.test.toml) checks all 20 results.

```sh
cerune run examples/inventory/loop.ceru
cerune project test --manifest examples/inventory/Cerune.toml --tests examples/inventory/Cerune.test.toml --allow-read examples/inventory
```

Each line of the [expected output](../../examples/inventory/expected/inventory.stdout) gives the warehouse number, whether it appears in the input and either `Some` with `(rows, net)` or `None`. For warehouse 10, the sum is 4 − 3 + 8 = 9.

```text
(10, true, Some{value: (3, 9)})
(4, true, Some{value: (1, 1)})
(11, false, None{})
(12, true, Some{value: (2, 0)})
```

## When does each change enter the total?

All five programs compare `u64` warehouse numbers with `==` and call `stock::record` to update the count and net change for each match. Four queries over six rows give 24 comparisons and six matches in total.

| Example | How to express the operation | What happens for warehouse 10 |
| --- | --- | --- |
| [Imperative loop](../../examples/inventory/loop.ceru) | Inside `for`, test the row with `if` and assign `total = stock::record(total, row.change)`. | Rows 1, 4 and 6 bring the total to 4, 1 and 9. |
| [Value-first calls](../../examples/inventory/receiver.ceru) | In `total.stock::record(row.change)`, `total` is the first argument and `row.change` is the second. | The same rows call the same function as in the loop. |
| [Pass a function to `fold`](../../examples/inventory/fold.ceru) | `step` captures `id` and takes the current total and the next row. It returns the total unchanged when the warehouse number differs. | Calls 1, 4 and 6 of the six calls to `step` add the changes. |
| [Data-oriented columns](../../examples/inventory/columns.ceru) | Read `changes[i]` only when the number at the same position in `ids` matches. | The matching indices are 0, 3 and 5 because indexing starts at zero. |
| [Select rows with `filter`](../../examples/inventory/filter.ceru) | Put the selection rule in `at_warehouse` and use a loop to total the rows it selects. | All six tests run before the loop adds the three changes in order. |

Compare the first two examples to try an object-oriented way to read the update. The compiler resolves the explicit name `stock::record`. It evaluates each argument once, from left to right. The assignment updates `total` with the value returned by the function.

The functional example gives `step` the type `fn(stock::Total, stock::Movement) -> stock::Total`. Use `fold` to carry a running total to the next row. If you also want to display the matching rows later, pass a `fn(stock::Movement) -> bool` to `filter` and reuse its array. This combines a declarative selection rule with a loop that specifies how to add the changes.

The columns example stores numbers and changes in two fixed arrays. For the other examples, `const fn movement` assembles `ROWS` from those columns at compile time. The [map example](../../examples/inventory_map.ceru) computes totals during registration so subsequent queries can look them up. Applying [`try_index_by`](../../examples/symbol_keys.ceru) to the raw movements with the warehouse as the key would keep the final +8 for warehouse 10. To store the sum of 9, add each new change to the previous total for that key.

The [regression tests](../../tests/modules/inventory_paradigms.rs) also send the four queries to the map and check the order of first appearance `[10, 4, 12]` alongside the answers. They replay all five programs from saved IR and VM images.

## Follow a call to its target and find where execution stops

```sh
cerune run-vm examples/inventory/fold.ceru --trace inventory-fold.jsonl
cerune emit-ir examples/inventory/fold.ceru
cerune emit-lir examples/inventory/fold.ceru --ssa --target x86_64-unknown-linux-gnu
cerune run-vm examples/inventory/fold.ceru --call-depth-limit 3
```

Choose a new file name for the trace. For warehouse 10 the `branch` events for `row.warehouse == id` read `true, false, false, true, false, true`. Each `true` is followed by a `call` to `record`. In the IR, follow `invoke` inside `fold` to the function that receives the captured `id`. In the [LIR](lir-observation.en.md), compare the function number for `record` with the `function_id` in `Call`.

Counting `main` as level 1, the loop, receiver and column examples need two levels. The predicate in `filter` needs three. The path `main → fold → step → record` needs four. The last command reaches the limit at `stock::record(total, row.change)` on the first match.

## Count the copies into dynamic arrays

```sh
cerune run-vm examples/inventory/fold.ceru --array-heap-limit 0
cerune run-vm examples/inventory/filter.ceru --array-heap-limit 96
cerune run-vm examples/inventory/filter.ceru --array-heap-limit 95
```

`filter` keeps three rows for warehouse 10. Each row has a `u64` and an `i64`, eight bytes each. The three working slots and three return slots coexist, taking 6 × 16 = 96 bytes. With 95 bytes, `return results` in the [standard module](../../src/standard/collections_transform.ceru) stops with `allocation-limit-exceeded` before the first report.

After timing, the [measurement program](../../experiments/timing/inventory.rs) uses a [helper](../../experiments/timing/vm_array_cost.rs) that copies the VM instructions and inserts a print of the source expression after each array operation being counted. It removes the extra lines and checks the original output again.

| Operation over four `filter` calls | Executions | Breakdown |
| --- | ---: | --- |
| `array.initialize-next` | 12 | `array_try_push` stores 3 + 1 + 0 + 2 rows, then the returns copy those six rows. |
| `array.reserve` | 5 | Two for warehouse 10, one for 4, zero for 11 and two for 12. |
| `array.allocate-elements` and `array.free-elements` | 8 each | Four working arrays and four return arrays, including empty arrays. |

The copy count covers instructions that initialize elements of dynamic arrays. The other four programs execute zero such instructions. Fixed-array reads, arguments passed by value and internal memory moves in the executor fall outside that count. `--array-heap-limit` measures live [dynamic array storage](owned-arrays.en.md) in bytes, including reserved slots.

## Check output and stop locations across spellings

The first command runs the regular tests, including all five programs under profiles A and B. The second tries all 3⁵ = 243 [syntax profiles](syntax-profile.en.md), with three choices for each of five settings.

```sh
cargo test --locked --test modules inventory_paradigms
cargo test --locked --release --test modules inventory_paradigms::all_inventory_profiles -- --ignored --exact --nocapture
```

| `[syntax]` setting | Profile A | Profile B | Result when preserving the original spelling |
| --- | --- | --- | --- |
| `let` | `required` | `forbidden` | `optional` matches B |
| `infer` | `required` | `forbidden` | `optional` matches B |
| `blocks` | `braces` | `indent` | `either` matches A |
| `conditions` | `parenthesized` | `bare` | `either` matches B |
| `function_bodies` | `block` | `expression` | `either` matches A |

For example, `rows: = stock::ROWS;` in `loop.ceru` omits `let`, so `optional` and `forbidden` produce the same line. If you add `let` and check the file, `optional` accepts the line and `forbidden` flags the added keyword.

For each profile, the test formats the five original programs and their shared `stock.ceru`, then checks that formatting them again gives identical text. Each setting yields two spellings here. Counting the six files together for the original input, the Windows release build produced 2⁵ = 32 distinct sets. In the reported distribution `{1: 1, 2: 5, 4: 10, 8: 10, 16: 5, 32: 1}`, the entry `4: 10` means that ten sets each came from four profiles.

The test runs every profile, including those that produce identical files. The eight routes are HIR, MIR, SSA, the VM and four variants obtained by applying each optimization separately to the original SSA. The full test checks 243 profiles × 5 programs × 8 routes = 9,720 runs per input, or 19,440 in total.

- With the original input, it checks all four output lines for warehouses 10, 4, 11 and 12.
- Changing the two movements for warehouse 12 to `9223372036854775807` and `1` takes the sum past the `i64` maximum on the second addition. The test compares the first three output lines, the `integer-overflow` code and the location of `total.net + change` in the formatted `stock.ceru`.

## Measure compilation and execution time

We used an optimized build on Windows x64 with a Ryzen 9 5950X and Rust 1.98.0. Each example ran five warm-ups and ten measured runs in rotating order. The table shows medians. Compilation includes reading the files and generating the VM instructions. Execution includes producing the four lines of output.

| Example | Compile (ms) | VM run (ms) | Minimum array limit (bytes) |
| --- | ---: | ---: | ---: |
| `loop` | 1.491 | 0.255 | 0 |
| `receiver` | 1.527 | 0.248 | 0 |
| `fold` | 1.978 | 0.460 | 0 |
| `columns` | 1.508 | 0.246 | 0 |
| `filter` | 2.158 | 0.540 | 96 |

```powershell
cargo build --release --locked --lib -j1
$lib = @('--extern', 'cerune_lang=target/release/libcerune_lang.rlib', '-L', 'dependency=target/release/deps')
rustc --edition 2024 -O @lib experiments/timing/inventory.rs -o target/inventory.exe
./target/inventory.exe
```

These measurements cover four scans of six rows. For sorted input or repeated queries, see the [comparison of binary search and map lookups](../../experiments/timing/README.en.md#record-stock-changes-and-look-up-warehouses). To store the latest change for each warehouse, compare [one insertion per row with batch insertion](../../experiments/timing/README.en.md#verify-batch-insertion-with-whitebase).

To time each compilation stage and all eight execution routes for two spellings, follow the [inventory timing instructions](../../experiments/timing/inventory_stages/README.en.md).
