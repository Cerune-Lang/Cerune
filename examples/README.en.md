# Cerune examples

[日本語](README.md)

The `.ceru` files in this directory are standalone examples. After [installing Cerune](../docs/getting-started.en.md), run `cerune run examples/hello.ceru` from the repository root. It prints `42`.

If you installed v0.13.0, use the [examples from that release](https://github.com/Cerune-Lang/Cerune/tree/v0.13.0/examples). On `master`, try [finding seats](formatting/blocks.ceru), [moving a point](point_path.ceru), [weighing parcels](parcel_totals.ceru), [checking stock](inventory_map.ceru) and [padding packet numbers](packet_log.ceru). With Rust and Cargo, use `cargo run --locked --bin cerune -- run examples/point_path.ceru` to run the v0.14.0 development compiler.

| Location | Purpose |
| --- | --- |
| This directory | Standalone programs; included in the batch runner |
| [Parallel computation](compute/cells.ceru) | [Compare CPU and GPU results](../docs/design/compute.en.md) for color, branching and heat transfer. |
| [Project entries](../docs/design/project-core.en.md) | List a product and its test, then call a shared function from either entry |
| [Copy a permitted file](project_permissions/Cerune.toml) | Review the read and create names, copy a UTF-8 file, and print its byte count. [Run the example](../docs/design/project-core.en.md#check-which-files-and-child-processes-an-application-can-use) |
| [Import a local project](project_dependencies/Cerune.toml) | Test `pkg:units::degrees` on four routes and verify `68` again after extracting the native distribution. [Select a version range](project_dependencies/Cerune.catalog.toml) or [use a pinned Git commit](project_dependencies/Cerune.git.toml). |
| [Temperature library](project_library/Cerune.toml) | Check the `degrees` library and run `weather` to convert 20 °C to 68 °F. |
| [Test routes and run order](project/Cerune.matrix.toml) | Check counter overflow on SSA and HIR and the argument `-2` on the VM. |
| [Line byte count and release plan](project_line_size/Cerune.release.toml) | Feed `桜\r\n` to `line-size` and count five bytes including the line ending. [Read the plan](../docs/design/project-core.en.md) |
| [Array and string limits](project_limits/Cerune.test.toml) | Give [an array copy or a string concatenation](project_limits/src/main.ceru) one byte less than it needs. Compare the failing expression and prior output. [Run the tests](../docs/design/project-core.en.md#test-array-and-string-allocation-limits) |
| [Replay across SSA passes](project_timing/Cerune.test.toml) | [Sum values](project_timing/src/main.ceru) with clock samples `0,77` and `0`. Compare the result and failure site. [Run the tests](../docs/design/project-core.en.md#replay-the-same-readings-before-and-after-optimization) |
| [Total six stock movements](inventory/README.en.md) | Answer four queries with a loop, value-first calls, `fold`, parallel ID and change columns, and `filter` (development) |
| [recursion](recursion/README.en.md) | Direct/mutual recursion, generic reuse, owned values and depth limits |
| [call_frames](call_frames/README.en.md) | Nested calls, independent copies, early returns, and observable WAT invocation storage |
| [host_calls](host_calls/README.en.md) | Small numeric functions also used for host-call comparisons, with an ordinary Cerune execution example |
| [dynamic_arrays](dynamic_arrays/README.en.md) | Dynamic array copies, ranges, nesting; IR/MIR/VM/C/LLVM/QBE/WAT/ASM/native-object execution |
| [build_native](build_native/README.en.md) | Build an executable with an explicit target/Clang; arguments, array copies, and generation records |
| [arguments](arguments/README.en.md) | Program arguments, empty values, UTF-8 bytes and seed selection; all existing routes |
| [Formatting](formatting/README.en.md) | Convert the [bus example](formatting/blocks.ceru) from indentation to braces. Try `let`, `infer` and [nested comments](formatting/comments.ceru) |
| [integer_parsing](integer_parsing/README.en.md) | Read integers from a whole string or a field and handle invalid syntax and overflow |
| [files](files/README.en.md) | Save and read back text, write binary integer fields, copy an ELF object, and look up a relocation's symbol name |
| [stdin](stdin/README.en.md) | Actual stdin lines/blank lines/EOF, prompt flush, UTF-8 byte counts; compared across routes |
| [Drawing and GUI](gui/README.en.md) | Draw radial patterns, project a cube, try buttons and save settings |
| [Gallery](gallery/README.en.md) | Grow a recursive flower, guide particles and trace rays to PNG |
| [io_protocol](io_protocol/README.en.md) | Output/evaluation order, explicit flush, and scripted input; distinguish EOF, empty lines, and failure (no stdin) |
| [ir_stages](ir_stages/README.en.md) | Execute short circuits, loops, and calls; observe HIR→MIR→LIR→Native lowering and target-specific ABI |
| [network](network/README.en.md) | Check TCP exchanges and EOF, TLS connections, HTTPS status and body size |
| [process_execution](process_execution/README.en.md) | Call an explicitly registered child; receive output, exit status, and failures as values and continue |
| [C function](ffi/README.en.md) | Compute a hypotenuse with `hypot` or get the process ID |
| [Repolarium](repolarium/README.en.md) | Read the Git branch and change count of each registered repository |
| [process_results](process_results/README.en.md) | Construct subprocess result values; handle nonzero exit, partial output, cleanup, and copies. Does not launch a process |
| [modules](modules/README.en.md) | Imports, single-file comparison, and expected failures |
| [runtime_conversion.ceru](runtime_conversion.ceru) | Convert −1, 0, 255 and 256 to `u8` and identify out-of-range inputs |
| [runtime_float.ceru](runtime_float.ceru) | Compare exact conversion, rounding and saturation, then handle precision loss and NaN |
| [runtime_index.ceru](runtime_index.ceru) | Catch an out-of-bounds read, then update the array and inspect the original copy |
| [runtime_boolean.ceru](runtime_boolean.ceru) | See when short-circuit evaluation skips a call and when the call reports division by zero |
| [runtime_slice.ceru](runtime_slice.ceru) | Identify an invalid slice at the call site and an invalid index inside the function |
| [runtime_assignment.ceru](runtime_assignment.ceru) | Trace the row, column and value in an assignment and see which step failed |
| [runtime_conditions.ceru](runtime_conditions.ceru) | Trace short circuits and updates after `continue`, then catch division by zero |
| [runtime_capture.ceru](runtime_capture.ceru) | Match a quotient or its failure reason and continue |
| [runtime_arithmetic.ceru](runtime_arithmetic.ceru) | Compute a packet size, handle overflow and check a shift count |
| [runtime_failures](runtime_failures/README.en.md) | Five expected stops: prior output and failing expressions |
| [source_files](source_files/README.en.md) | Rust API examples: parse type/function files separately and compare origins; no imports |

## Execute IR directly

Run `cargo run --quiet -- run-ir examples/ir_execution.ceru` to try functions, array copies, iteration, and string concatenation. `run` is the same execution route; use `run-vm` to compare with the VM. `emit-ir` shows the shared program.

| Example | Output |
| --- | --- |
| [ir_execution.ceru](ir_execution.ceru) | `Hello, IR` → `Hello, 世界` → `["Cerune", "世界"]` |

Other normal examples also work with `run-ir`. Batch scripts use direct IR execution through `run`; `cargo test --test examples --test ir_executor` compares both routes and expected values.

## Run all examples

Run from the repository root. Subdirectories are outside the batch runner.

| Environment | Run all | Select examples / reuse a build |
| --- | --- | --- |
| PowerShell | `.\scripts\run-examples.ps1` | `-Pattern "matrix*.ceru"` / `-SkipBuild` |
| WSL / Bash | `bash scripts/run-examples.sh` | `--pattern 'matrix*.ceru'` / `--skip-build` |

The runner shows names, output, exit status, and a summary. WSL needs its own Rust environment. Bash builds into `target/unix` by default, or `CARGO_TARGET_DIR` when set; reuse requires a build in the same location.

To run one example or inspect its representations, replace the filename below:

```sh
cargo run --quiet -- run examples/linear_regression.ceru
cargo run --quiet -- emit-ir examples/linear_regression.ceru
cargo run --quiet -- emit-bytecode examples/linear_regression.ceru
cargo run --quiet -- emit-c examples/linear_regression.ceru
```

## Reproduce a fixed seed

[deterministic_seed.ceru](deterministic_seed.ceru) reproduces integer sequences using i64 arithmetic. Seed 1 begins with 48271, 182605794 and 1291394886. It also checks zero/maximum seeds and zero iterations.

Run `cargo run --quiet -- run examples/deterministic_seed.ceru`. Seeds are source constants, not CLI arguments or OS randomness. This is the baseline for the [argument design](../docs/design/dogfooding-inputs.en.md).

## Writing programs that explain a decision

In the [timetable example](matching_rows.ceru), where would you make a blank search field select every row? The following choices help the next reader find the code to change.

| Reader's question | Example |
| --- | --- |
| How do I find the original line? | `lines: [string; 5]` holds the text and `rows: [i64]` holds the indices to display. When searching a slice, name its starting index in the original array `first_row`. Then `first_row + row` explains how to find the original line. |
| Who decides what a blank field means? | `matching_rows` uses `array_empty::<i64>()` to return an empty array of indices `[]` for an empty query. The comment explains that the early return clears the highlights when the user clears the field. Since `contains` returns `true` for an empty query, removing this branch and its comment selects all rows, including the header. |
| Which parts can we reuse? | Let `contains` do the text matching. Choose `positions_if` from `std:collections::select` to collect all matching indices or `position_if` from `std:collections::search` to stop at the [first match](first_alert.ceru). |
| What does a number mean? | The [whitespace test in `trim_ascii`](../src/standard/string_edit.ceru) spells the byte value 32 as [`ascii::SPACE`](../src/standard/ascii.ceru). The constant names the character and the parameter `byte: u8` tells us the unit. |
| What happens on an error? | For an empty search string, [`replace_all`](../docs/design/standard-library.en.md#selecting-matching-timetable-rows) returns `Err` with `EmptyNeedle`. As in the [input validation example](lookup_field.ceru), use `match` to show what to print and what to do next for each result. |

Follow the project's [Syntax Profile](../docs/design/syntax-profile.en.md). After [formatting](../docs/design/formatting.en.md), check that `港` selects `[1, 3, 4]` and an empty query gives `[]` (or `[0, 1, 2, 3, 4]` after the change). When changing the implementation, verify the [order of predicate calls and the expression that stops execution](../tests/modules/stable_order.rs), then compare time and array usage on the [same 64 rows](../experiments/timing/README.en.md#collect-indices-of-rows-containing-港).

## Find examples by type

The tables cover numeric ranges and representative uses. `infer` requests type inference rather than naming a value type; `void` means a function returns no value. See [floating_point.ceru](floating_point.ceru) and [functions.ceru](functions.ceru).

### Signed integers: negative and positive values

| Type | Range | Example | What to observe |
| --- | --- | --- | --- |
| `i8` | −128 through 127 | [sensor_calibration.ceru](sensor_calibration.ceru) | widening a small negative correction to `i16` before arithmetic |
| `i16` | −32768 through 32767 | [sensor_calibration.ceru](sensor_calibration.ceru) | signed readings, widened to `i32` for aggregation |
| `i32` | −2147483648 through 2147483647 | [maximum_subarray.ceru](maximum_subarray.ceru) | adding and comparing positive and negative changes |
| `i64` | −9223372036854775808 through 9223372036854775807 | [integer_limits.ceru](integer_limits.ceru) | minimum, maximum, and a check before overflow |

### Unsigned integers: nonnegative values and bits

| Type | Range | Example | What to observe |
| --- | --- | --- | --- |
| `u8` | 0 through 255 | [color_blending.ceru](color_blending.ceru), [bit_flags.ceru](bit_flags.ceru) | color channels and setting, clearing, or toggling eight bits |
| `u16` | 0 through 65535 | [color_blending.ceru](color_blending.ceru) | widening `u8` colors before addition, then converting the average back |
| `u32` | 0 through 4294967295 | [population_statistics.ceru](population_statistics.ceru) | values around three billion, widened to `i64` for aggregation |
| `u64` | 0 through 18446744073709551615 | [u64_values.ceru](u64_values.ceru), [packet_counter.ceru](packet_counter.ceru) | maximum, high bit, unsigned comparison/division, functions, arrays, copies, and exact conversions |

Ordinary integer overflow stops execution. [wrapping.ceru](wrapping.ceru) detects a carry in a 32-bit sum and computes a hash from the low 32 bits of each product. Convert explicitly with `i64(value)` or `convert<i64>(value)`; [integer_conversions.ceru](integer_conversions.ceru) compares both spellings. Untyped integers and array indices use `i64`. Widths describe numeric ranges; generated targets currently use 64-bit storage even for small integers. See [u64 representations](../docs/design/u64.en.md).

Run `cerune run examples/integer_format.ceru`. Passing the code offset `6896` to [`hex_u64`](../docs/reference/language.en.md#format-an-integer-as-a-string) gives `"1af0"`. The example uses `concat` to prepend `"0x"`. The code shrank from 1024 to 960 bytes, so `decimal_i64` returns `"-64"` for the change.

### Floating point: fractions and precision

| Type | Representation | Example | What to observe |
| --- | --- | --- | --- |
| `f32` | 32-bit floating point | [floating_point.ceru](floating_point.ceru), [logistic_map.ceru](logistic_map.ceru) | rounding and computation differences from `f64` |
| `f64` | 64-bit floating point | [floating_point.ceru](floating_point.ceru), [small_values.ceru](small_values.ceru) | small-value display and arithmetic rounding; floats without type information default to `f64` |

[Read decimal strings](float_parsing/values.ceru) compares two f32 halfway cases and prints negative zero, overflow and invalid input.

[Read numeric fields](float_parsing/ranges.ceru) uses `parse_f64_in` and `parse_f32_in` to read each number directly from `星|1.5|-0.5|0.25`.

[measurement_statistics.ceru](measurement_statistics.ceru) and [normalized_histogram.ceru](normalized_histogram.ceru) convert between integers and floats. `convert<T>` succeeds only when it preserves the value. `trunc<T>` discards the fractional part toward zero. These are separate from ordinary floating-point arithmetic rounding.

| Conversion example | What to observe |
| --- | --- |
| [truncating_conversions.ceru](truncating_conversions.ceru) | `3.7 → 3`, `-3.7 → -3`, `u8` boundaries, `u64`, constants and type arguments |
| [truncating_evaluation_order.ceru](truncating_evaluation_order.ceru) | Arguments evaluated once from left to right, skipped conversions through short-circuiting, independent array copies |
| [rounding_conversions.ceru](rounding_conversions.ceru) | Compare all five rounding modes at positive/negative midpoints |
| [rounding_quantities.ceru](rounding_quantities.ceru) | Floor for cells, ceil for required boxes; observe constant expressions and results |
| [saturating_conversions.ceru](saturating_conversions.ceru) | Clamp colors to u8; NaN, infinities, and type endpoints |
| [rounding_evaluation_order.ceru](rounding_evaluation_order.ceru) | Preserve argument order, short-circuiting, and array copies |

[Observe generation](../docs/design/rounding-conversions.en.md#try-it) from the same source through IR, bytecode, and annotated LLVM/ASM.

### Booleans and strings

| Type | Values | Example | What to observe |
| --- | --- | --- | --- |
| `bool` | `true` / `false` | [boolean_comparisons.ceru](boolean_comparisons.ceru), [short_circuit.ceru](short_circuit.ceru) | comparison, negation, and skipped evaluation through short-circuiting |
| `string` | immutable UTF-8 content | [string_values.ceru](string_values.ceru), [string_byte_length.ceru](string_byte_length.ceru), [string_scalar_count.ceru](string_scalar_count.ceru), [string_concat.ceru](string_concat.ceru) | Japanese text, equality, byte length, concatenation, and independent copies after reassignment |

[string_range.ceru](string_range.ceru) finds complete `print` fields in `海|print|printf|星|print` and prints their byte offsets `4` and `21`.

[string_join.ceru](string_join.ceru) joins the station names in a slice to produce `品川・川崎`. It also shows how separators preserve empty fields.

Run `cerune run examples/matching_rows.ceru`. The example tests each row for `港` with `contains` from `std:string::edit` and collects the matching indices with `positions_if` from `std:collections::select`. In `lines[2 .. 5]`, the original indices 3 and 4 become 1 and 2. See [row selection and text edits with `trim_ascii` and `replace_all`](../docs/design/standard-library.en.md#selecting-matching-timetable-rows).

Run `cerune run examples/symbol_order.ceru` to compare names with [`std:string::order`](../docs/reference/language.en.md#compare-strings-in-utf-8-byte-order) and sort their indices with [`std:collections::sort`](../docs/reference/language.en.md#sort-indices-while-keeping-the-input-in-place). The two `add` entries appear in source order, line 7 followed by line 12.

[string_origins.ceru](string_origins.ceru) traces string operations through Cerune IR and annotated LLVM. String content is immutable; mutable bindings can be reassigned.

### Arrays and products: combining types

| Type form | Example | What to observe |
| --- | --- | --- |
| Dynamic array `[T]` | [copy.ceru](dynamic_arrays/copy.ceru), [nested.ceru](dynamic_arrays/nested.ceru), [repeat.ceru](dynamic_arrays/repeat.ceru) | Empty ranges, runtime repetition, independent copies, nesting, functions, enums, iteration |
| Tuple `(i64, u8)` | [tuple_bindings.ceru](tuple_bindings.ceru) | Dividing `123` by ten gives `(12, 51)`, the quotient and the ASCII code for the last digit. All three digits give `[49, 50, 51]` |
| Fixed array `[T; N]` | [fixed_arrays.ceru](fixed_arrays.ceru), [bubble_sort.ceru](bubble_sort.ceru) | indexing, element updates, and independent copies |
| SQL values and rows | [sqlite_values.ceru](sqlite_values.ceru) | Build the five parameters for an SQL statement and match null, integer, real, text and blob values |
| SQLite SELECT | [query.ceru](sqlite/query.ceru) | Bind five values and read the returned row in IR, MIR, SSA, the VM, generated C, LLVM, QBE, WAT, or Native. [Connection settings](../docs/design/sqlite.en.md) |
| Count tables in a selected DB | [table_count.ceru](sqlite/app/table_count.ceru) | A registered application runs a read-only query with permissions reviewed in `project plan`. [Run by name](../docs/design/sqlite.en.md#run-a-registered-application-by-name) |
| Save a four-byte TCP packet to SQLite | [tcp_blob.ceru](sqlite/app/tcp_blob.ceru) | Insert the bytes from `peer` into `packets(payload BLOB)` and echo them after commit |
| Check the packet before storing it | [checked_packet.ceru](sqlite/app/checked_packet.ceru) | Select `packet-store` in `Cerune.locked.toml` to accept only packets ending in CR and LF. [Try it](../docs/design/sqlite.en.md#check-the-last-two-bytes-before-storing-a-packet) |
| Product `type Point { ... }` | [product-point.ceru](product-point.ceru), [product_arrays.ceru](product_arrays.ceru) | fields, defaults, and arrays of products |
| Nested arrays and products | [function_values.ceru](function_values.ceru), [u64_values.ceru](u64_values.ceru), [string_lookup.ceru](string_lookup.ceru) | combining numbers or strings and passing values to functions |
| Fixed capacity and used length | [bounded_sequence.ceru](bounded_sequence.ceru) | Empty/full/invalid lengths; a capacity-four value, not a dynamic array |
| Ownership across calls | [owned_arguments.ceru](owned_arguments.ceru) | Independent fixed arrays, argument order, unused arguments, and returned-value lifetime; loops within a 22-byte string budget |
| Reads and value copies | [borrowed_reads.ceru](borrowed_reads.ceru) | Array display/comparison, temporary projections, independent updates; runs with a 30-byte string budget |
| Nested copies and lifetime | [array_copy_lifetimes.ceru](array_copy_lifetimes.ceru) | Dynamic strings inside fixed arrays: survival after return, range copies, independent updates |
| Range copy into fixed capacity | [array_window.ceru](array_window.ceru) | Empty/invalid ranges, evaluation order, short circuiting, independent source updates; not a borrowed slice |
| Aggregate equality | [aggregate_comparison.ceru](aggregate_comparison.ceru) | Arrays/products/sums, operand order, constants and generic functions |
| Aggregate display | [aggregate_display.ceru](aggregate_display.ceru) | Nested values, maximum u64, quoted strings, preserved NUL/CR/LF |

### Sum types: values for each alternative

| Example | Type and behavior |
| --- | --- |
| [sum_lookup.ceru](sum_lookup.ceru) | `enum Lookup`: found string/u64 payload or a missing entry |
| [sum_divide.ceru](sum_divide.ceru) | `enum Division`: success/zero-divisor/overflow values allow processing to continue |
| [sum_values.ceru](sum_values.ceru) | Array/product payloads, copies, construction order, reassignment inside an arm |
| [option_result.ceru](modules/option_result.ceru) | Read the first element as an `Option<T>`, convert to `Result<T, string>`, and print `42` or `empty` |
| [checks.ceru](modules/checks.ceru) | Use `std:test` to keep the actual midpoint or report why a check failed |
| [port.ceru](modules/port.ceru) | Validate ports, return a format error to the caller with `?` and continue through the last port `443` |
| [total.ceru](modules/total.ceru) | Sum numeric rows and skip invalid or out-of-range values with `binding-else` and `continue` |
| [modules/sum_lookup.ceru](modules/sum_lookup.ceru) | Imported public enum, construction, exhaustive branching |
| [match_values.ceru](match_values.ceru) | Match results, guards, type arguments, constant array lengths |
| [match_guards.ceru](match_guards.ceru) | One subject evaluation, ordered/skipped guards, independent copies, continue/break |
| [modules/aggregate_match.ceru](modules/aggregate_match.ceru) | Compare/display public enums/constants; match expression in a separate file |

[Comparison, display, branching, and generation rules](../docs/design/aggregate-values.en.md).

### Compile-time constants

| Example | What it demonstrates |
| --- | --- |
| [constants.ceru](constants.ceru) | u64 limits, strings, f32/struct/array constants, independent copies, and short circuiting |
| [standard_constants.ceru](standard_constants.ceru) | Use standard constants to calculate the angle of a second hand and the storage for one minute of readings |
| [packet_sizes.ceru](packet_sizes.ceru) | Use `const fn` to round packet sizes up to multiples of four and check the table with the same function at runtime |
| [packet_offsets.ceru](packet_offsets.ceru) | Pass four packet sizes by value to a `const fn`. The returned array holds four starting offsets and the total byte count. |
| [modules/constants.ceru](modules/constants.ceru) | Import public settings computed using a private calibration constant |

### Product update expressions

| Example | Checks |
| --- | --- |
| [product_update.ceru](product_update.ceru) | Update u64, strings, arrays, and nested structs while preserving originals |
| [point_path.ceru](point_path.ceru) | Compare `start.move_right(5).climb(2)` with `climb(move_right(start, 5), 2)` and check that they reach the same point |
| [product_update_order.ceru](product_update_order.ceru) | Evaluate the base once, preserve field order, skip inherited defaults, short circuiting and loops |
| [modules/product_update.ceru](modules/product_update.ceru) | Update using imported types and functions |

[Update semantics](../docs/design/product-updates.en.md).

### Combining many arguments

[function_arguments.ceru](function_arguments.ceru) compares a nested seven-argument call with an eleven-argument value transfer.

| Type | What to observe |
| --- | --- |
| `i64` | `observed(1)` through `observed(7)` execute once in order; the nested call preserves the sum `28` |
| `u64` | The maximum value and high bit survive in arguments beyond the fourth |
| `f32`, `f64`, `bool` | Mixing with integers preserves `1.5`, `2.5`, and `true`; comparisons print `true` |
| `string` | Japanese text, NUL, CR, and LF pass through unchanged |
| Arrays and products | Updating a callee's array copy leaves the original unchanged; product results remain independent |

Argument counts and types must match the declaration; there is no fixed count limit. See [function placement and validation](../docs/design/functions.en.md).

## Basics and control flow

| Example | Demonstrates |
| --- | --- |
| [hello.ceru](hello.ceru) | a first example: name two integers, add them, and show the result with `print` |
| [greeting.ceru](greeting.ceru) | Pass a `string` name to a function and build a greeting with `concat` |
| [shopping_total.ceru](shopping_total.ceru) | Sum a `u64` price array with `for … in` and print the total and change |
| [integer_format.ceru](integer_format.ceru) | Use `std:num::format` to report the code offset, byte count and change in size as `code offset=0x1af0 bytes=960 delta=-64` |
| [packet_log.ceru](packet_log.ceru) | Use `std:num::format` for a four-digit packet number, two hexadecimal flag digits and three digits after the sign of the byte count change |
| [countdown.ceru](countdown.ceru) | Use a mutable `i64` and `while` to print 3, 2, 1 and finish |
| [short_circuit.ceru](short_circuit.ceru) | combining conditions with `&&`/`\|\|` to skip unnecessary division, indexing, and function calls |
| [conditional.ceru](conditional.ceru) | `if` / `else` and scope |
| [else_if.ceru](else_if.ceru) | `else if` chains, ordered condition checks, and optional final `else` |
| [value_selection.ceru](value_selection.ceru) | Use `if` to choose a quotient and remainder. Call `divide` only when capacity is positive |
| [scope_exit.ceru](scope_exit.ceru) | Try two reservations. See when `defer` releases the first one as `?` returns the second failure |
| [loop_control.ceru](loop_control.ceru) | `while`, `break`, and `continue` |
| [for_sum.ceru](for_sum.ceru) | `for` and assignment as its start statement |
| [generic_functions.ceru](generic_functions.ceru) | Reuse aggregation/copying with explicit types and lengths: strings, u64, products, sums |
| [generic_pairs.ceru](generic_pairs.ceru) | Swap two strings and update a pair of arrays after copying |
| [generic_inference.ceru](generic_inference.ceru) | Infer types and lengths from arguments and compare with an explicit call |
| [generic_constraints.ceru](generic_constraints.ceru) | Use numeric constraints to extract the low bit, halve a float and clamp a value |
| [split_fields.ceru](split_fields.ceru) | Split `tags=海::🌙::::A::` into a name and field sizes in bytes, including empty and trailing fields |
| [line_sizes.ceru](line_sizes.ceru) | Find CRLF and return byte counts on each side |
| [first_alert.ceru](first_alert.ceru) | Find the first reading above a threshold, counting from the start of the borrowed slice |
| [matching_rows.ceru](matching_rows.ceru) | Collect the indices of timetable rows containing `港` and print those rows in order |
| [scalar_positions.ceru](scalar_positions.ceru) | `std:string::scalars` in the v0.14.0 development build. Read a café name from the start with `next` and slice out 🌙 by its byte range. Pass a function to `fold` to count Unicode scalar values in the full name |
| [parcel_types.ceru](parcel_types.ceru) | Use [type aliases](../docs/design/type-aliases.en.md), count parcels heavier than 500 g in a loop and collect their weights with the same test |
| [borrowed_record.ceru](borrowed_record.ceru) | Read measurements through a [borrowed record](../docs/design/borrowed-records.en.md) and keep a copy of the morning batch |
| [borrowed_operations.ceru](borrowed_operations.ceru) | Compute the box count and total weight for a shipping manifest. Choose two functions for each record format and pass them to `manifest` in `BatchOps<T>`. Both functions have type `fn(borrow T) -> i64` and [borrow the record](../docs/design/borrowed-records.en.md) to read its original array (v0.14.0 development build) |
| [search_rows.ceru](search_rows.ceru) | [Search parcels from either end](../docs/design/standard-library.en.md#searching-records-by-a-key) for a minimum item count. The predicate passed to `position_by` and `rposition_by` borrows each parcel record (v0.14.0 development build) |
| [recall.ceru](recall.ceru) | [Borrow both the rows and the query](../docs/design/standard-library.en.md#borrowing-both-the-rows-and-the-query) to find the first and last parcels containing recalled products (v0.14.0 development build) |
| [parcel_limits.ceru](parcel_limits.ceru) | Ask which parcels, any or all, using one predicate with [`filter`, `any` and `all`](../docs/design/collection-transform.en.md) |
| [symbol_lookup.ceru](symbol_lookup.ceru) | [Compare a string with a record](../docs/design/ordered-lookup.en.md) in a name index and read every line that defines the name |
| [symbol_keys.ceru](symbol_keys.ceru) | Compare [searching for the first declaration and indexing declarations by name](../docs/design/collection-map-set.en.md#queries-and-registration-keys) (development) |
| [symbol_keys_by_type.ceru](symbol_keys_by_type.ceru) | Pass [specialized function values](../docs/design/generic-functions.en.md#function-values-with-explicit-types-and-lengths) to find functions and constants by file number and name (development compiler) |
| [symbol_index.ceru](symbol_index.ceru) | Index declarations by name in a [hash table](../docs/design/collection-hash.en.md) and report unresolved names |
| [parcel_totals.ceru](parcel_totals.ceru) | Compare a loop total with [saving three batch weights using `map` and adding them with `fold`](../docs/design/collection-transform.en.md) |
| [parcel_weights.ceru](parcel_weights.ceru) | [Borrow each parcel record with `map_rows`](../docs/design/collection-transform.en.md#weigh-each-parcel-by-borrowing-its-record) to calculate the three weights for a shipping manifest (v0.14.0 development build) |
| [parcel_columns.ceru](parcel_columns.ceru) | [Borrow each row with `fold_rows` or read two columns with `try_zip_fold`](../docs/design/collection-transform.en.md#get-the-same-total-from-batch-records-and-two-columns) to weigh the same five boxes. Then try a shorter second column. |
| [shape_product.ceru](shape_product.ceru) | [Check axis lengths with `try_fold`](../docs/design/collection-transform.en.md#returning-the-first-error) and find the first negative length or the first multiplication that would overflow `i64` (development build) |
| [layer_chain.ceru](layer_chain.ceru) | [Borrow layer records with `try_fold_rows`](../docs/design/collection-transform.en.md#returning-the-first-error) to count parameters in a 2 → 3 → 1 network. Then try connecting three outputs to four inputs (development build) |
| [ordered_lookup.ceru](ordered_lookup.ceru) | Find deliveries in the same minute by binary search and sum their weights |
| [symbol_order.ceru](symbol_order.ceru) | Follow indices in name order and print line numbers in source order for matching names |
| [packet_fifo.ceru](packet_fifo.ceru) | When both slots are full, deliver the oldest packet and retry the pending one. |
| [task_deque.ceru](task_deque.ceru) | Put an urgent task at the front of a deque, cancel the task at the back and reuse its slot. |
| [block_arena.ceru](block_arena.ceru) | Assign typed IDs to blocks and build a loop that jumps back to its entry. |
| [reachable_blocks.ceru](reachable_blocks.ceru) | Use a deque and a bit set to find unreachable blocks in the MIR of `for_sum.ceru`. |
| [lookup_field.ceru](lookup_field.ceru) | Read warehouse numbers from a line and compare stock totals from binary search and a full scan |
| [inventory_map.ceru](inventory_map.ceru) | Record changes as they arrive in a [map and a set](../docs/design/collection-map-set.en.md) and distinguish missing records from zero net change (development) |
| [lookup_binding.ceru](lookup_binding.ceru) | Look up the most recent binding and return its index and slot |
| [sample_window.ceru](sample_window.ceru) | Sum a borrowed window, find an item and replay a seeded sequence |
| [path_record.ceru](path_record.ceru) | Find NUL, slice UTF-8 and inspect a file name and extension |
| [generic_evaluation_order.ceru](generic_evaluation_order.ceru) | Generic forwarding, argument evaluation order, short-circuiting |
| [functions.ceru](functions.ceru) | typed functions, parameters, results, and `void` functions |

## Data structures

| Example | Demonstrates |
| --- | --- |
| [constant_array_lengths.ceru](constant_array_lengths.ceru) | Shared fixed sizes, forward references, type identity, functions, strings/u64/enums, and copies |
| [modules/constant_array_lengths.ceru](modules/constant_array_lengths.ceru) | Imported dimensions and private constants used inside public types |
| [array_iteration.ceru](array_iteration.ceru) | `for … in` aggregation/search, indices, early exit, and captured copies |
| [array_iteration_values.ceru](array_iteration_values.ceru) | Iterate strings/u64/nested arrays/products/sums; mutate per-iteration copies |
| [array_length.ceru](array_length.ceru) | Aggregate using element counts; constants, nesting, arrays of strings/u64/products/sums, and copies |
| [array_length_order.ceru](array_length_order.ceru) | Evaluate calls/elements once despite a known length; short circuiting and loop conditions |
| [ring_buffer.ceru](ring_buffer.ceru) | cycling a storage position with `%` to keep the latest four values and their average |
| [string_lookup.ceru](string_lookup.ceru) | linear search by a string key in an array of structs, returning display text or a default |
| [product-point.ceru](product-point.ceru) | grouping point coordinates in a struct, with field defaults and access |
| [fixed_arrays.ceru](fixed_arrays.ceru) | indexing, summation, and linear search in fixed arrays, and independent values after copying |
| [product_arrays.ceru](product_arrays.ceru) | arrays of structs, nearest-point search, and array value copies |
| [function_values.ceru](function_values.ceru) | passing and returning structs and nested fixed arrays as values |
| [count_matching.ceru](count_matching.ceru) | Pass a predicate to count even and positive values in the same array |
| [thresholds.ceru](thresholds.ceru) | Capture different thresholds with the same anonymous function and count readings above each |
| [visit_lines.ceru](visit_lines.ceru) | Pass two functions to `visit` to print the same lines first as plain text and then with a file name and line number ([save and replay](../docs/reference/cli.en.md#run-a-saved-program)) |
| [packet_counter.ceru](packet_counter.ceru) | Pass a high-bit u64 sequence, u8 flags, and immutable text in a product; run with the Cerune encoder |
| [packet_fields.ceru](packet_fields.ceru) | Read a four-byte name length and distinguish a cut through a UTF-8 character from a truncated header |
| [native_values.ceru](native_values.ceru) | Pass u64, integers, floats, strings, and structures through four mixed arguments; follow execution and machine code on Windows/Linux |

## Numerical computation

| Example | Demonstrates |
| --- | --- |
| [float_rounding.ceru](float_rounding.ceru) | Per-operation f32/f64 rounding, differences from FMA, negative zero and nonfinite values |
| [time/elapsed.ceru](time/elapsed.ceru) | Sum 1 through 99 and check the monotonic clock. [Batch timing](../experiments/timing/README.en.md) |
| [measurement_statistics.ceru](measurement_statistics.ceru) | computing a fractional mean and variance from integer samples, then storing them exactly as `f32` |
| [normalized_histogram.ceru](normalized_histogram.ceru) | converting integer counts to probabilities and recovering the original counts |
| [square_root.ceru](square_root.ceru) | unrolled square-root approximation steps |
| [while_square_root.ceru](while_square_root.ceru) | repeated square-root approximation with `while` |
| [logistic_map.ceru](logistic_map.ceru) | result differences between `f32` and `f64` computation |
| [matrix_vector_product.ceru](matrix_vector_product.ceru) | multiplying a 3-by-3 matrix by a three-element vector using nested fixed arrays |
| [matrix_composition.ceru](matrix_composition.ceru) | passing structs and nested arrays through functions to compose 2-by-2 matrices and transform a vector |
| [population_statistics.ceru](population_statistics.ceru) | widening large `u32` values to `i64` for aggregation, returning average and maximum in a struct |
| [heat_diffusion.ceru](heat_diffusion.ceru) | four steps of heat diffusion along a rod, computing new temperatures from the previous array |
| [linear_regression.ceru](linear_regression.ceru) | learning a line from five points while observing slope, intercept, and loss |

## Algorithms

| Example | Demonstrates |
| --- | --- |
| [color_blending.ceru](color_blending.ceru) | widening `u8` color channels to `u16` before adding and averaging them |
| [sensor_calibration.ceru](sensor_calibration.ceru) | correcting `i16` readings with an `i8` offset, then aggregating in `i32` |
| [maximum_subarray.ceru](maximum_subarray.ceru) | maximum sum of a contiguous `i32` subarray, converting a `u32` position to an index |
| [subset_sum_bits.ceru](subset_sum_bits.ceru) | finding reachable sums together using shifts and bitwise OR |
| [euclidean_gcd.ceru](euclidean_gcd.ceru) | greatest common divisor with the Euclidean algorithm |
| [fibonacci.ceru](fibonacci.ceru) | the Fibonacci sequence and update order for multiple values |
| [factorial.ceru](factorial.ceru) | factorial with `for` |
| [collatz.ceru](collatz.ceru) | Collatz steps and conditional state transitions |
| [prime_check.ceru](prime_check.ceru) | trial-division primality testing and early exit |
| [integer_square_root.ceru](integer_square_root.ceru) | integer square root with binary search |
| [exponentiation_by_squaring.ceru](exponentiation_by_squaring.ceru) | exponentiation by squaring |
| [pythagorean_triples.ceru](pythagorean_triples.ceru) | Pythagorean triples with nested `for` loops |
| [bubble_sort.ceru](bubble_sort.ceru) | in-place bubble sort by swapping elements in a `mut` fixed array |
| [xor_neural_network.ceru](xor_neural_network.ceru) | XOR inference with a tiny neural network and fixed-array weights |
| [coin_change.ceru](coin_change.ceru) | dynamic programming for minimum coin counts, followed by reconstruction of the chosen coins |
| [shortest_paths.ceru](shortest_paths.ceru) | all-pairs shortest paths by gradually allowing more intermediate towns |

## Reading output and intermediate results

`\0`, `\r`, and `\n` below denote NUL, CR, and LF. Arrows and commas separate output lines. Japanese comments in each source describe their order.

| Example | Output and interpretation |
| --- | --- |
| `u64_values.ceru` | Starts with `u64 → 18446744073709551615 → 9223372036854775808 → 0`. Reassignment preserves copies; the high bit stays positive |
| `sum_lookup.ceru` | `空\0\r\n\n6\n未登録\n`. IR shows variant tags, the subject copy, and branches |
| `constants.ceru` | Starts with `128 → 18446744073709551615 → 9` (string byte length). Updating an array copy to `99` leaves both struct constants at `10`. IR shows initializers and evaluated values |
| `standard_constants.ceru` | `30 → half turn → 480` ASCII “30” means 30 seconds. The hand turns halfway around the dial, and one `f64` angle per second takes 480 bytes per minute. |
| `packet_sizes.ceru` | `[4, 4, 4, 8] → true`. A 3-byte payload brings the total to 5 bytes, so 3 bytes of padding make 8. At runtime, `packet_size` agrees with all four entries in `TABLE`. |
| `packet_offsets.ceru` | `[0, 4, 8, 12, 20] → true → [0, 4, 12, 16, 24] → [4, 4, 4, 8]`. The runtime calculation matches `OFFSETS`. Increasing the second packet from 4 to 8 bytes in a copy raises the total from 20 to 24 bytes. The last line shows the original `SIZES`. |
| `product_update.ceru` | Original/updated sequence: `9223372036854775808 / 9223372036854775809`; array element: `10 / 99` |
| `point_path.ceru` | `(10, 20) → (15, 22) → true`. Move 5 right and 2 up while keeping the starting point |
| `product_update_order.ceru` | Starts with `base → default → replacement → 2`. Defaults run only when creating the base, never on updates or copies |
| `function_arguments.ceru` | Starts with `引数の評価順`, `1` through `7`, then `28` |
| `string_origins.ceru` | `日本語\0\ntrue\nfalse\n`; no `skipped`. Compare IR and annotated LLVM: equality `#7` and short circuit `#14` lead to calls/branches ([walkthrough](../docs/reference/cli.en.md#following-llvm-origins)) |
| [string_byte_index.ceru](string_byte_index.ceru) | Read the three bytes of `桜`, NUL, CR and LF, and observe the evaluation order of the string and index |
| `string_byte_length.ceru` | `0, 9, 3, 2, 3, 4, 7, 3, 9, left, right, 9, false, false, 6, 10`, each with LF. `left`/`right` run once; no `skipped`. `byte_len` covers UTF-8 lengths, copies, calls, arrays, and defaults |
| `generic_functions.ceru` | Totals `6 → 9223372036854775809 → 4`, original/replaced strings, product and sum values |
| `generic_pairs.ceru` | `海 → 空 → 3 → 5 → 9` |
| `generic_inference.ceru` | `空 → 3 → 3 → 255` |
| `count_matching.ceru` | 4 even numbers and 2 positive numbers |
| `thresholds.ceru` | 4 readings above 18 and 2 above 22 |
| `visit_lines.ceru` | `add` → blank line → `load` → `("ops.txt", 1, "add")` → `("ops.txt", 2, "")` → `("ops.txt", 3, "load")` |
| `generic_constraints.ceru` | `100 → 1 → 1.5 → 0.25` |
| `split_fields.ceru` | `tags → 3 → 4 → 0 → 1 → 0` |
| `line_sizes.ceru` | `Some{value: (3, 3)} → Some{value: (0, 3)} → None{}` |
| `first_alert.ceru` | `Some{value: 1} → Some{value: 1} → None{}` |
| `matching_rows.ceru` | `[1, 3, 4] → -港 08:30 → +港 08:45 → +空港 09:30 → [1, 2] → []` |
| `scalar_positions.ceru` | `(12, 16) → Some{value: "🌙"} → 8`. The byte range for 🌙 starts at 12 and ends just before 16. The `e` and combining accent `\u{301}` count as two scalar values |
| `parcel_types.ceru` | `3 → [550, 700, 550] → 3`. The count matches the array length |
| `borrowed_record.ceru` | `2 → 12 → 9 → {name: "morning", readings: [12, 17]}`. The morning readings survive replacement with the evening batch |
| `borrowed_operations.ceru` | `(3, 900) → (5, 1200)`. The first shipment has three boxes weighing 300, 200 and 400 g. The second has two 300 g boxes and three 200 g boxes. With `--array-heap-limit 56`, both calculations fit in the space used by the two original arrays |
| `search_rows.ceru` | `Some{value: 1} → Some{value: 0} → Some{value: 1} → None{}`. Only the second parcel has at least three items, both have at least one, and neither has four. The searches reuse the arrays holding the four weights with `--array-heap-limit 32` |
| `recall.ceru` | `Some{value: 1} → Some{value: 2}`. The second parcel contains 110 and the third contains 305. Both searches reuse the product lists and the recall list with `--array-heap-limit 56` |
| `parcel_limits.ceru` | `[550, 700, 550] → true → false`. The test excludes exactly 500 g |
| `symbol_lookup.ceru` | `(3, 5) → 3 → 10 → (3, 3)`. `size` occurs on lines 3 and 10, with no match for `remove` |
| `symbol_keys.ceru` | Looking up `add` on line 12 finds `b.ceru`. Searching by name alone finds `a.ceru`. The first two rows give `false` for the line 12 declaration and `true` for the name `add`. [Map and set output](../tests/fixtures/dynamic-arrays/symbol-keys.stdout) |
| `symbol_keys_by_type.ceru` | In `l`, `tick` is on line 6 and `limit` gives `None{}`. In `r`, `tick` is on line 9 and `limit` has value `30`. |
| `symbol_index.ceru` | The order stays `["add", "size"]` and `add` moves to line 12. `unused` yields `None{}` and appears once in the unresolved names |
| `parcel_totals.ceru` | `1650 → [500, 550, 500] → 1650`. Both totals include the 100 g crate |
| `parcel_weights.ceru` | `1650 → [500, 550, 500] → 1650`. The second parcel weighs 100 + 150 + 200 + 100 = 550 g |
| `parcel_columns.ceru` | `1650 → Ok{value: 1650} → Err{error: {left_len: 3, right_len: 2}}`. The crate weighs 100 g. The last call lacks the weight for the third group. |
| `ordered_lookup.ceru` | `(1, 4) → 15 → (4, 4) → (0, 2)` |
| `symbol_order.ceru` | `(1, "add", 7) → (4, "add", 12) → (3, "append", 11) → (0, "size", 3) → (2, "size", 10) → {name: "size", line: 3}` |
| `packet_fifo.ceru` | `("full", 9) → (7, 2) → (8, 1) → (9, 3)` |
| `task_deque.ceru` | `("cancel", 20) → ("run", 90) → ("run", 10) → ("run", 30)` |
| `block_arena.ceru` | `0 → 1 → 2` |
| `reachable_blocks.ceru` | `0 → 1 → 2 → 5 → 4 → 3 → 6 → 7 → ("unreachable", 8)` |
| `packet_log.ceru` | `packet=0007 flags=0x0a delta=-003`. The byte count fell from 64 to 61, giving `-003` |
| `lookup_field.ceru` | `{warehouse: 10, rows: 3, net: 9} → ("invalid format", 5, 11) → {warehouse: 11, rows: 0, net: 0} → ("out of range", 19, 39) → {warehouse: 12, rows: 2, net: 0}` |
| `inventory_map.ceru` | `[10, 4, 12]` lists IDs in order of first appearance. Warehouse 11 gives `None{}` and 12 gives `Some{value: (2, 0)}`. The [five ways to total movements](inventory/README.en.md) also show the single record for warehouse 4. |
| `lookup_binding.ceru` | `Some{value: (2, 30)} → Some{value: (0, 10)} → Some{value: (1, 30)} → None{}` |
| `sample_window.ceru` | `59 → 80 → 0 → 4294967295 → 2 → 12 → 1 → 64538327 → 1478294467` |
| `path_record.ceru` | `12 → src/星.ceru → none → 星.ceru → ceru → true → true → true` |
| `generic_evaluation_order.ceru` | `評価順 → 配列 → 添字 → 2 → 末尾 → false → true`; does not print `呼ばれない` |
| `constant_array_lengths.ceru` | Dimensions `2 → 3`, row totals `6 → 15`; after an update the original remains `6` and the copy is `99`. Also prints string lengths/bytes and u64 boundaries |
| `array_iteration.ceru` | Positive total `15`; search index `2` and `未登録`. Visits `1 → 2 → 3` despite original-array updates; original second element becomes `99` |
| `array_iteration_values.ceru` | String indices/byte lengths/contents and u64 boundaries. After copy updates, original row starts remain `1 → 3`, original product count `10`; sums print `空 → 海` |
| `array_length.ceru` | Aggregation: `4 → 20 → 4 → 118 → 20`; updating a copy preserves the original. Type examples: `2 → 3 → 2 → 9 → 2 → 2 → 2` (`9` is the string byte count) |
| `array_length_order.ceru` | `make → 10 → 20 → 2`; the second call precedes `later → 5`. No `skipped`; loop-condition `2` appears three times, including the exit check |
| `coin_change.ceru` | Minimum coin counts for amounts 1–6, then selected coins `3 → 3` |
| `shortest_paths.ceru` | Distance from town 0 to 3, then a 4×4 distance table in row order; `-1` means unreachable |
| `heat_diffusion.ceru` | Five temperatures per step for four steps, then the saved initial center temperature |
| `linear_regression.ceru` | Initial loss; epoch, slope, intercept, and loss every ten epochs; finally the prediction for input 3 |
| `integer_limits.ceru` | Normally succeeds. Uncomment an expression at the end to inspect overflow and its diagnostic location |

Change `rate` (the learning step size) or the iteration count in `linear_regression.ceru` to compare learning progress. It learns slope/intercept using gradient descent; `xor_neural_network.ceru` uses fixed weights for inference and does not train XOR.

## Generated output and checks

The VM, C, LLVM, QBE, WAT, Windows/Linux ASM, and native objects support the types and features above including dynamic arrays. Mutable arrays support in-place sorting and dynamic programming; [recursion](recursion/README.en.md) also demonstrates independent parent values and depth limits.

| Route | Requirements / observation |
| --- | --- |
| C | External C compiler; compile and run as below |
| LLVM | Explicit Windows/Linux target ([commands](../docs/reference/cli.en.md#llvm-target-selection)) |
| QBE | Explicit Linux x86-64 target |
| WAT | WebAssembly environment with output host functions |
| ASM / native objects | Windows x64 or Linux x86-64; explicit target and tools. `native_values.ceru` covers mixed arguments and value passing ([external tools](../docs/design/native-code.en.md), [internal encoder](../docs/design/native-encoder.en.md)) |

```sh
cargo run --quiet -- emit-c examples/string_lookup.ceru -o target/string_lookup.c
clang -std=c11 target/string_lookup.c -o target/string_lookup
```

Run with `./target/string_lookup` in Bash or `.\target\string_lookup.exe` on Windows. For annotated LLVM, for example:

```sh
cargo run -- emit-llvm examples/string_byte_length.ceru --target x86_64-unknown-linux-gnu --annotate-origins -o target/string-byte-length.ll
```

| Check | Command / scope |
| --- | --- |
| Batch runner | Commands at the top; checks exit status |
| Array iteration | `cargo test --test array_iteration`; example output, copies, control, diagnostic locations |
| Expected output | `cargo test --test examples` |
| C strings | `cargo test --test c_strings`; compare with the VM, with and without optimization |
| LLVM strings | `cargo test --test llvm_strings`; compare VM/C/LLVM bytes |
| QBE / WAT / ASM strings | `cargo test --test string_routes` ([tools and scope](../docs/design/strings.en.md#validation-scope)) |
| Full checks | `bash scripts/test.sh`; fmt, Clippy, all test targets |

`u64_values.ceru` is checked against known output across routes. String byte lengths are also checked against expected bytes; the [observation fixture](../tests/fixtures/observation/string-byte-length/) contains small inputs and each representation.

Missing default compilers may skip execution comparisons. Setting `CERUNE_TEST_CC` / `CERUNE_TEST_LLVM_CLANG` makes the selected compilers mandatory. CI requires Clang and also runs AddressSanitizer / UndefinedBehaviorSanitizer checks.
