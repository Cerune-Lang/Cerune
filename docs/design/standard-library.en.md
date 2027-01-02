# Using and extending the standard library

[日本語](standard-library.ja.md) · [Imports and declarations](standard-modules.en.md) · [Operations by execution route](v1-readiness.en.md)

Consider a program that checks whether a commit passed CI. The application decides which ID counts as a match. Other applications can use the same certificate checks and response handling.

```text
Application   Repolarium compares the reply with local HEAD
                     ↑ status, HTTP code, byte count, completion, body
Standard API  https::get("checks", 4096u64)
                     ↓ common IR operation and source location
Runtime       check the registered address, name, path, time and byte limits
                     ├ certificate accepted → send one GET and read the response
                     └ record the outcome when tracing is enabled
Trace         call site, operation, registration index, counts, status, HTTP code if known
```

To [run this example](secure-clients.en.md), register the destination at startup. A single file and a project use the same function. In a [project](project-core.en.md), the name must appear in both the application's request and the operator's grants. The operator changes the configuration to select another service. Diagnostics and traces omit the URL, headers and body.

## From import to execution

1. **Read declarations.** The compiler resolves names beginning with `std:` from [bundled sources](../../src/standard). An unknown name produces a diagnostic at the import. Resolution needs no file search or package download.
2. **Select a target.** Generated programs retain unused functions. For example, `std:process` suffices for the result types. Importing `std:process::run` requires a matching runtime or host in the generated program.
3. **Execute the operation.** The program opens a connection or starts a child when it reaches the call. A recorded event lets you inspect the result.

The [import test](../../src/modules/compatibility.rs) imports each module by itself and executes `print(true);`. With no configured services, HIR, MIR, SSA and the VM each print one line containing `true`. With the default features, the test also checks emission of C, LLVM, QBE and native objects for Windows x64 MSVC and Linux x86-64 GNU, plus WAT. In Cerune v0.13.0, `cerune backends` shows whether QBE is enabled. For imports marked **executors only** below, emission reports the unsupported operation even if the program only imports the module. Individual operation tests cover linking and actual I/O.

```sh
cargo test --locked --lib modules::compatibility
```

## Inputs, failures and checks

Prefix the names in this table with `std:`. The linked guides describe OS, linker and host requirements. Use the [failure guide](error-handling.en.md) to see when the caller can continue and which files or transfer counts to inspect.

| Modules and operations | What to supply and what to check |
| --- | --- |
| `num::limits`, `num::float::limits`, `math::constants`, `time::units`, `bytes::units`, `ascii` | Check [constant types and values](../reference/language.en.md#standard-module-constants) and convert to the required units. |
| `math`, `collections` | `sum` adds in order using the element type and stops on integer overflow. An out-of-range `get` returns `None`. Pass ascending integers to `lower_bound`. [Example](../../examples/sample_window.ceru) |
| `collections::transform` (v0.14.0 development) | The [parcel examples](collection-transform.en.md) use `map` to weigh each batch and `fold` to total the weights. `try_zip_fold` returns `Ok` with the result for equal-length columns or `Err` with both lengths if they differ. `filter` lists the weights over the limit. `any` checks whether at least one parcel exceeds it and `all` checks whether every parcel does. |
| `map_rows` and `fold_rows` in `collections::transform` (development) | Both borrow one record at a time. In the examples, `map_rows` returns the [parcel weights](collection-transform.en.md#weigh-each-parcel-by-borrowing-its-record) in input order as `[500, 550, 500]`. `fold_rows` returns the [total including the crate](collection-transform.en.md#get-the-same-total-from-batch-records-and-two-columns). |
| `try_fold` and `try_fold_rows` in `collections::transform` (development) | `try_fold` passes each [axis length](../../examples/shape_product.ceru) by value. `try_fold_rows` passes a borrowed [layer record](../../examples/layer_chain.ceru) to each step. Both [return the first `Err`](collection-transform.en.md#returning-the-first-error). An empty slice returns the initial value in `Ok`. |
| `collections::map`, `collections::set` (development) | In the [inventory example](collection-map-set.en.md), a map stores each warehouse’s record count and net change. A set lists IDs in order of first occurrence. Use `get_by` to find the first of [several declarations with the same name](#looking-up-declarations-with-the-same-name) and `try_index_by` to keep the last for each name. |
| `collections::hash` (development) | A [hash table](collection-hash.en.md) computes the starting slot from the key. `try_index_by` indexes rows by a key such as a name. `try_collect` builds a set in first occurrence order. |
| `collections::select`, `string::edit` | To [find timetable rows containing `港`](#selecting-matching-timetable-rows), test each row with `contains` and collect its index with `positions_if`. |
| `bytes`, `string`, `string::scalars`, `string::split`, `path` | `bytes::find` returns a [byte offset from the start of the borrowed slice](error-handling.en.md). Use `scalar_count` for Unicode scalar values. Strings preserve NUL, CR and LF. The path function `extension` inspects a string using the selected separators. [Example](../../examples/path_record.ceru) |
| `bytes::read_le`, `encode_u16_le`, `encode_u32_le`, `encode_u64_le` | Short reads return `None`. Encoders return fixed arrays. [Read ELF fields and write a file](../../examples/files/README.en.md) |
| `num`, `num::float`, `option`, `result`, `runtime`, `test` | Inspect return values for invalid syntax, range errors, missing values and numerical error. [Propagate a failure](error-handling.en.md) to the caller. Updates completed before a failure in an expression supported by [attempt](runtime-diagnostics.en.md) remain visible. |
| `random`, `time` | Feed the previous result to `next_u31`. For [repeatable timing tests](../../experiments/timing/README.md), supply the same sequence of nanoseconds to `monotonic_ns`. |
| `env`, `io`, `draw`, `draw::space`, `draw::batch`, `gui`, `gui::drag` | Fix arguments at startup. The byte limit for [line input](line-input.en.md) includes the line ending. [Display tests](gui.en.md) feed the same events and compare the order of drawing commands. |
| `fs`, `fs::bytes` | Read or create a file under the granted directory. [If writing fails after creation](file-io.en.md), even an empty file causes the next run to stop with `already-exists`. |
| `process`, `process::run`, `db`, `db::run` | Launch a [child process](subprocess-execution.en.md) by its registered name and inspect termination and cleanup. Give each [SQLite](sqlite.en.md) run its own database in the same initial state. Compare rows and transaction outcomes. |
| `net::tcp`, `net::tcp::server`, `net::tcp::lease`, `net::https` | Register destinations and listeners. Check the received prefix and transfer count for [TCP](tcp-client.en.md). Transferring the right to close a connection invalidates the previous ticket. Enable `tls` and compare [TLS and HTTPS](secure-clients.en.md) with synthetic responses. |
| `task`, plus `process::task`, `process::session` and `net::tcp::task` (the latter three require an executor) | `task` supplies ticket and state types. Collect [asynchronous results](async-io.en.md) even after requesting cancellation and check completed transfers. Use `process::session` to close the child’s input and collect its exit status. |
| `ffi` (executors only) | Register [C functions](c-ffi.en.md) by name and signature. The operator supplies `--ffi-config`. [Registered applications](../../examples/ffi/README.en.md) also use `ffi-targets` with `--permissions-sha256`. |

## When to stop searching

These examples use `std:collections` in Cerune 0.12.0. The measurements apply to the inputs in each row ([#671](https://github.com/Cerune-Lang/Cerune/issues/671), [#699](https://github.com/Cerune-Lang/Cerune/issues/699)).

| What to find | Search and result |
| --- | --- |
| [The first 日 in Nerune](https://github.com/Cerune-Lang/Nerune/blob/ced9918ba12e1c62de559e85b57c3de874696ad0/examples/bpe_priority.ceru) | For `A日A日`, calling `position` to find 262 in the token sequence `[69, 262, 69, 262]` returns `Some{value: 1}`. |
| [A merge rule in Nerune](https://github.com/Cerune-Lang/Nerune/blob/ced9918ba12e1c62de559e85b57c3de874696ad0/src/tokenizer.ceru#L160-L182) | A prototype that repeatedly called `position` to find the left token ran more slowly on the VM for 32 consecutive copies of `A`. Checking rules directly in priority order and stopping at the first applicable rule reduced pair-to-rule comparisons for `A日A日` from 60 in a full scan to 26. |
| [A JSON field in Paletta](https://github.com/Cerune-Lang/Paletta/blob/f0372824b8ecdc2be2c4a39b1e737abb58a0643d/docs/json.en.md) | `member` borrows the names for `position` and the values for `get` at the matching index. Avoiding both array copies lowered the minimum array heap limit for processing all four input lines from 256 B to 208 B on HIR, MIR, SSA and VM on Windows x64. |

## Searching a borrowed slice

Use [`std:collections::ordered`](ordered-lookup.en.md) to find a run of equal keys in a sorted integer slice with `equal_range`. In the development [name index](../../examples/symbol_lookup.ceru), `equal_range_by` takes a function that compares a record with a search string. Searching for `"size"` returns `(3, 5)`, so you can read the definition lines from entries 3 and 4.

To read a key from a field in a string, pass its start and end byte offsets to [`std:num::range`](integer-parsing.en.md).

The following three examples use `import "std:collections::search" as items;`. Indices start at zero in the supplied slice.

| What to find | Call and result |
| --- | --- |
| [A sequence of bytes](../../examples/line_sizes.ceru) | `items::find_range(borrow data, borrow newline)` returns the first match as `Option<(i64, i64)>`. The pair gives the start and exclusive end. CRLF between `sky` and `sea` gives `(3, 5)`. A trailing CR alone gives `None`. |
| [A reading above a threshold](../../examples/first_alert.ceru) | `items::position_if(borrow readings, over(18))` returns the first index that passes the predicate as `Option<i64>`. It calls the predicate once per visited item in order, stopping at the first match. An empty slice makes zero calls. |
| [Shadowed names](../../examples/lookup_binding.ceru) | `items::rposition_if(borrow scope, matches)` scans backwards and returns the first matching index it encounters as `Option<i64>`. Indices count from zero at the start of the borrowed range. |

`find_range` uses element equality (`==`). An empty needle matches at `(0, 0)` even on empty input. When searching repeatedly, choose how to advance after an empty match. Searching n items for m items takes at most `(n - m + 1) × m` element comparisons when m ≤ n. Each comparison can take longer for nested arrays.

Both `position_if` and `rposition_if` call a `fn(T) -> bool` once per visited item. An empty slice returns `None` with zero calls. If a predicate stops execution, the output so far and the failing expression remain available.

The [execution tests](../../tests/modules/values.rs) run all three examples with a zero-byte array heap limit. Search borrows the slice and passes each visited item to the predicate by value. Searching a single record holding a dynamic array of two `i64` values uses 32 bytes in either direction, including the original array and the predicate argument.

Cerune v0.13.0 can save all three examples as IR and VM images. The two that pass predicates use [IR 70 and VM 63](../reference/cli.en.md#run-a-saved-program). In the readings example, `over(18)` captures the threshold `18`. In the variable search, the anonymous function in `lookup` captures a name such as `"color"`. The [replay tests](../../src/ir/image/tests/captured_dispatch.rs) check that the searches return the same indices after loading.

## Searching records by a key

The v0.14.0 development build of [`std:collections::search`](../../src/standard/collections_search.ceru) can borrow one record at a time. In the [parcel example](../../examples/search_rows.ceru), the first parcel contains one item and the second contains three.

```cerune
fn contains_at_least(borrow parcel: Parcel, count: i64) -> bool {
    return array_len(parcel.weights) >= count;
}

print(search::position_by(borrow parcels, 1, fn contains_at_least));
print(search::rposition_by(borrow parcels, 1, fn contains_at_least));
```

With `import "std:collections::search" as search;`, use `position_by` to start at the front or `rposition_by` to start at the back. Both parcels contain at least one item. The forward search returns `Some{value: 0}` and the reverse search returns `Some{value: 1}`. A minimum of four items gives `None{}`.

Cerune evaluates the query expression once before the search. The predicate has type `fn(borrow T, Q) -> bool`. It borrows each row of type `T: Record` and receives the query `Q` by value. A dynamic array in the query incurs a copy at each call. Here the query is an integer, so the two original arrays holding four weights fit in `--array-heap-limit 32` throughout the search.

### Borrowing both the rows and the query

In the [product recall example](../../examples/recall.ceru), each parcel lists its product codes in `products`. The recall lists the affected codes, 110 and 305, in `recall.affected`.

```cerune
print(search::position_with(borrow parcels, borrow recall, fn needs_inspection));
print(search::rposition_with(borrow parcels, borrow recall, fn needs_inspection));
```

The three parcels contain `[101]`, `[203, 110]` and `[101, 305]`. Searching from the front finds code 110 first and returns `Some{value: 1}`. Searching from the back finds 305 first and returns `Some{value: 2}`.

| How to pass the query | Forward and reverse searches | Predicate type |
| --- | --- | --- |
| Pass a value such as a number or a string | `position_by`, `rposition_by` | `fn(borrow T, Q) -> bool` |
| Borrow a record, such as a list of affected products | `position_with`, `rposition_with` | `fn(borrow T, borrow Q) -> bool` |

`T` and any borrowed `Q` must satisfy the [`Record` constraint](generic-functions.en.md#borrowed-records-and-required-operations). Both borrows are read-only, so you can even pass `borrow rows[1]` as the query to compare one row against the others. Cerune evaluates the index once before the search.

All four functions call the predicate at most *n* times for a slice of length *n*. An empty slice returns `None{}` without a call. A match returns an index relative to the start of the slice. If the predicate stops with an error, the output so far and the location of the failing expression remain available.

The borrowed searches use constant working space. In this example the five product codes and the two recalled codes occupy 56 bytes. Passing the query by value brings the peak to 88 bytes because the search and the active predicate each receive a 16-byte copy. See [how to measure the difference](../../experiments/timing/README.en.md#borrowing-the-array-in-a-search-query).

**Saved IR and VM images.** The loader compares saved standard module sources with the compiler's bundled text. If an application saved with v0.13.0 or an earlier development build imports `std:collections::search`, follow the [upgrade instructions](v1-readiness.en.md) to rebuild it from its original sources with the development compiler.

## Selecting matching timetable rows

The [timetable example](../../examples/matching_rows.ceru) imports [`std:collections::select`](../../src/standard/collections_select.ceru) as `select` and [`std:string::edit`](../../src/standard/string_edit.ceru) as `edit`. The predicate captures the query `港` and tests each line with `edit::contains(line, query)`.

| Operation | Result and interpretation |
| --- | --- |
| `select::positions_if(borrow lines, matches)` | `positions_if` passes each element by value to the predicate `matches` once, in order. It returns the matching indices in an array of type `[i64]`. The whole timetable gives `[1, 3, 4]`. The slice `lines[2 .. 5]` gives `[1, 2]` because its first index is zero. |
| `edit::contains("空港", "港")` | The UTF-8 bytes match, so the result is `true`. An empty query also matches. To clear the selection when the user clears the search field, `matching_rows` returns `[]` before calling the predicate. |
| `edit::trim_ascii("\t港 08:30\r\n")` | Removing ASCII whitespace (`0x09` through `0x0D` and `0x20`) from both ends gives `"港 08:30"`. Interior spaces and full-width spaces stay in the text. |
| `edit::replace_all("aaaaa", "aa", "x")` | Search the original string from left to right, resuming after each match. The result is `Ok{value: "xxa"}`. An empty needle returns `Err{error: EmptyNeedle{}}`. |

`positions_if` grows the index array on demand as it finds matches. Zero matches give `[]`. An empty slice makes zero predicate calls. The [tests](../../tests/modules/stable_order.rs) check the timetable output after saving and loading both IR and VM images. The [64-row benchmark](../../experiments/timing/README.en.md#collect-indices-of-rows-containing-港) shows how array usage changes with the number of matches.

`replace_all` returns `Result<string, ReplaceError>`. It counts the output bytes first, writes them into a temporary array and converts the result to a string in one step. If UTF-8 validation fails, the `offset` in `InvalidUtf8` gives the byte position in the output. The [heap limit test](../../tests/std_string.rs) replaces each `x` in `"海x\0x\r\n"` with `🚀`, producing 14 bytes. Lowering the array limit from 112 to 111 bytes stops execution while allocating the temporary array.

## Looking up declarations with the same name

In [symbol_keys.ceru](../../examples/symbol_keys.ceru) for the v0.14.0 development build, `add` appears on line 7 of `a.ceru` and line 12 of `b.ceru`. The call `dict::get(borrow files, second)` matches both the name and the line number, returning `Some{value: "b.ceru"}`.

If you know only the name, use `dict::get_by(borrow files, "add", fn named)`. It calls `dict::position_by` to find the first matching index, `Some{value: 0}`, so the result is `Some{value: "a.ceru"}`. The call `set::contains_by(borrow rows[0 .. 2], "add", fn named)` returns `true` because the first two rows include the declaration on line 7.

What changes if the map includes the fourth row as well as the first three? The line numbers in `rows` are 7, 3, 12 and 7 in that order.

| Call | Declarations kept |
| --- | --- |
| As written, `dict::try_index_by(borrow rows[0 .. 3], fn name_of, 2)` | `add` on line 12 and `size` on line 3 |
| With all four rows, `dict::try_index_by(borrow rows, fn name_of, 2)` | The last `add` brings the value back to line 7. `size` stays on line 3. |
| As written, `set::try_collect(borrow rows, 3)` | Only the fourth row repeats both a name and a line number, so lines 7, 3 and 12 remain in order. |

See [queries and registration keys](collection-map-set.en.md#queries-and-registration-keys) for how `named` compares names and `name_of` extracts one key per row.

## Looking up symbols by their original numbers

The [name and line number example](../../examples/symbol_order.ceru) numbers symbols in source order. To list them by name, pass a comparison function to [`stable_indices_by`](../reference/language.en.md#sort-indices-while-keeping-the-input-in-place). Following the returned indices `[1, 4, 3, 0, 2]` visits the two entries named `add` in their original order, 1 then 4.

- [`less` and `compare`](../reference/language.en.md#compare-strings-in-utf-8-byte-order) in `std:string::order` stop at the first differing byte or the end of the shorter string. For a common prefix of *k* bytes they take O(*k* + 1) time and O(1) extra space.
- `std:collections::sort` merges *n* indices with O(*n* log *n*) comparisons and index operations and O(*n*) extra space. The comparison function receives elements by value. Include the cost of copying any dynamic arrays they contain. If a comparison fails, execution stops at the failing expression and retains earlier output.
- Returning five indices currently needs 80 bytes for the array and its copy. The merge buffer has already been released. With a 79-byte array limit, the [test](../../tests/modules/stable_order.rs) stops at the return.
- Cerune v0.13.0 saves this example with `by_name` in IR 70 and VM 63. The [replay tests](../../tests/main_entry/images.rs) check the order of equal names and the call trace.

We tried replacing the custom comparison and merge in [SASHIMI’s object writer](https://github.com/Cerune-Lang/SASHIMI/blob/3da39eb3fc94be818f973e0bfa50d7482f1a1fa7/cerune/object.ceru) with the two development functions. In generated C, four sorts made ten comparisons in each version. Whole index array copies fell from ten to four. HIR, MIR, SSA and VM produced two ELF and two COFF files identical to the originals byte for byte. In a [64-item comparison](../../experiments/timing/README.en.md#reading-64-symbols-in-name-order), insertion sort needed fewer comparisons for already sorted input.

## Reusing slots in a queue

[`std:collections::fifo`](../reference/language.en.md#using-an-array-as-a-queue) lets you retrieve items in the order they arrived. The [packet example](../../examples/packet_fifo.ceru) keeps packets 7, 8 and 9 at indices 0, 1 and 2 in `packets`. The queue holds two of those indices at a time in `slots`.

| Operation | Contents of `slots` | `head` | `len` | Queued packet numbers in delivery order |
| --- | --- | ---: | ---: | --- |
| Queue 7 and 8 | `[0, 1]` | 0 | 2 | 7 → 8 |
| Try to add 9 and get `Full` | `[0, 1]` | 0 | 2 | 7 → 8 |
| Deliver 7 | `[0, 1]` | 1 | 1 | 8 |
| Write the index of packet 9 to `slots[0]` | `[2, 1]` | 1 | 2 | 8 → 9 |

Run `cerune run examples/packet_fifo.ceru`. The first line is `("full", 9)`. The next three lines, `(7, 2)`, `(8, 1)` and `(9, 3)`, give each packet number and payload size in bytes in delivery order.

When space is available, `plan_push` compares `len` with the number of slots from `head` to the end of the slice. Once those slots are occupied, the write index wraps around to the beginning. `plan_pop` returns `head` as the index to read. Both operations compute the index in O(1) time and leave the remaining items in place.

Keep using the same range of the same array. A `Cursor` records the front index, item count and capacity. A different slice of the same length also passes the capacity check. After a successful read or write, advance to `next` and plan the next operation from that cursor. If you abandon an operation and try again later, discard the old `Ready` and plan again from the current cursor.

Reading or writing an item by value also costs time and space to copy any dynamic arrays it contains. A removed item stays in its slot until you overwrite it or release the array. In this example a read or write copies one `i64` index. The `deliver` function borrows the payload from `packets` to read its length.

## Double-ended queues

A double-ended queue (deque) lets you add or remove an item at either end. The development version of [`std:collections::deque`](../reference/language.en.md#deque-operations) uses the same slots and cursor as FIFO.

In the [task scheduler](../../examples/task_deque.ceru), tasks 10 and 20 occupy two of the three slots. To put urgent task 90 first, write it at index 2, the position just before index 0 when the indices wrap around.

| Operation | Slots in index order | Front index | Execution order |
| --- | --- | --- | --- |
| Add 10 and 20 at the back | `[10, 20, 0]` | 0 | 10 → 20 |
| Add 90 at the front | `[10, 20, 90]` | 2 | 90 → 10 → 20 |
| Cancel 20 at the back | `[10, 20, 90]` | 2 | 90 → 10 |
| Add 30 at the back | `[10, 30, 90]` | 2 | 90 → 10 → 30 |

Run `cerune run examples/task_deque.ceru`. The program reports the cancellation of 20, then runs 90, 10 and 30 in order. Canceling 20 reduces the count to two. The next addition can reuse its slot even though the array still holds 20.

## Bit sets

A bit set uses one bit per number to record membership. The development version of [`std:collections::bitset`](../reference/language.en.md#bit-set-operations) can track 65 numbers, 0 through 64, in two `u64` words. The first word covers 0 through 63. The low bit of the second word represents 64.

The [reachability example](../../examples/reachable_blocks.ceru) keeps block numbers waiting for inspection in a deque and records the ones already visited in a bit set.

```sh
cerune emit-mir examples/for_sum.ceru
cerune run examples/reachable_blocks.ceru
```

The first command shows how Cerune represents the [loop that computes a sum](../../examples/for_sum.ceru). Labels starting with `bb` identify basic blocks, groups of instructions that run in sequence. The example lists each block's successors in `targets`. At a branch it puts the true successor at the front and the false successor at the back.

| Block taken from the front | Next blocks, in order | Why |
| --- | --- | --- |
| 1 | 2 → 3 | Block 2 continues the loop and block 3 leaves it. |
| 2 | 5 → 3 → 6 | Block 5 goes first. Block 6 goes behind the waiting block 3. |
| 5, 4, then 1 again | 3 → 6 | Block 4 leads back to 1. Its bit is already set, so the traversal proceeds to 3. |

The last line reads `("unreachable", 8)`. The `continue` jumps from 5 to 4, leaving no way into block 8 just after it. The traversal explores both successors in a chosen order. When the loop actually runs, the condition selects one successor at each branch.

## An arena of basic blocks

The loop header points to the body, and the body points back to the header. Which one do you create first?

The development version of [`std:collections::arena`](../reference/language.en.md#arenas-and-typed-indices) gives array elements typed IDs. Here, an arena is an array whose elements keep their IDs as new elements are appended. Each `Block` can store the next block's ID, `arena::Id<Block>`. A path can lead back to the same block while the array holds just one copy of each block.

The [loop example](../../examples/block_arena.ceru) fills in the condition last.

| Step | 0 (header) | 1 (body) | 2 (exit) |
| --- | --- | --- | --- |
| Reserve two slots and fill the header with a placeholder | `Pending` | Free | Unreserved |
| Make the body jump to 0 | `Pending` | `Count` → 0 | Unreserved |
| Reserve a third slot and append the exit | `Pending` | `Count` → 0 | `Stop` |
| Set both branch targets in the header | `Test` → 1 or 2 | `Count` → 0 | `Stop` |

Run `cerune run examples/block_arena.ceru`. The header checks `count < 3`. The body prints `count`, increments it by one and returns to the header. The loop visits 0 → 1 → 0 → 1 → 0 → 1 → 0 → 2. Only the three visits to the body produce output, one line each for `0`, `1` and `2`.

An import traversal also uses two kinds of numbers that start at zero, the depth and the file ID. The [comparison of typed IDs and integers](../../experiments/timing/arena.en.md) shows what happens if you store the depth where a file ID belongs.

## Reading one scalar at a byte offset

In a v0.14.0 development build, `import "std:string::scalars" as s;` gives you [`next` and `fold`](../../src/standard/string_scalars.ceru). In the [shop name example](../../examples/scalar_positions.ceru), count bytes from zero in `"港のCafe\u{301}🌙"`.

| Starting byte offset | Result of `s::next` | What it means |
| --- | --- | --- |
| 9 | `Value` | `e` occupies `9..10` and the accent that follows occupies `10..12`. |
| 12 | `Value` | 🌙 has value `127769u32` (U+1F319) and occupies `12..16`. |
| 13, 14, 15 | `Inside` | This byte lies inside the four-byte encoding of 🌙. |
| 16 | `End` | The string ends here. An empty string ends at offset 0. |
| −1, 17 | `OutOfBounds` | The offset is negative or exceeds the byte length. |

The `scalar` field of `Value` holds a Unicode scalar value (`value: u32`), its starting byte offset (`start: i64`) and the first offset after it (`end: i64`). Resume at `end` to read the next scalar. This works well for a search that can stop early. Pass `start` and `end` to `slice` from `std:string` to extract the match.

To compute a total, use `s::fold(text, initial, fn step)`. It passes the running result and the next `Scalar` to `step` once per scalar in source order. An empty string returns `initial`. If `step` stops execution, you can inspect the failing expression and all output up to that point.

The shop name takes 16 bytes and contains eight scalars. The `e` and its accent look like one letter, and the reader preserves both scalars as written. One call to `next` examines at most four bytes. `fold` makes a single pass. Both read directly from the string without building an array or a substring. The usual rules for memory use and call depth apply to copying the accumulator and running `step`.

See [Unicode chapter 3, section 3.9, D76](https://www.unicode.org/versions/Unicode17.0.0/core-spec/chapter-3/) for the definition of a scalar value and [RFC 3629 section 3](https://www.rfc-editor.org/rfc/rfc3629#section-3) for the byte encodings.

## Splitting text

Use `import "std:string::split" as split;` to call [these functions](../../src/standard/string_split.ceru). The [example](../../examples/split_fields.ceru) splits `tags=海::🌙::::A::` at the first `=`, then reads fields separated by `::` on the right. Their lengths in bytes are 3, 4, 0, 1 and 0.

| Call | Result on a match |
| --- | --- |
| `split::once(text, separator)` | Returns the text on either side of the first separator as `Option<(string, string)>`. Later separators stay in the right field. An empty separator gives `("", text)`. |
| `split::range(text, start, end, separator)` | Returns the start and exclusive end of the first separator wholly within `[start, end)` as `Option<(i64, i64)>`. Both byte offsets count from the start of the original string. |

Both functions return `None` for a missing separator. `range` requires `0 ≤ start ≤ end ≤ byte_len(text)` and both offsets at the start of a Unicode scalar or the end of the string. Invalid ranges return `None`. An empty separator matches at `(start, start)`, so the example checks for it before entering the loop.

Matching uses exact UTF-8 bytes. NUL, CR and LF can all serve as separators. A split can fall between `e` and a combining accent. `range` works with both string and array heap limits set to zero. `once` uses `slice` from `std:string`. Each field other than the empty string or the entire input needs a temporary array and a new string. Exceeding a heap limit stops execution at the allocation.

## Formatting integers

The [code layout example](../../examples/integer_format.ceru) writes offset 6896 as `0x1af0` and the change in size as `-64`. Import `"std:num::format"` as `fmt`. Use `fmt::decimal_i64` for signed decimal, `fmt::decimal_u64` for unsigned decimal and `fmt::hex_u64` for lowercase hexadecimal. The caller supplies any prefix such as `0x` and any units.

The [packet log](../../examples/packet_log.ceru) [sets a minimum digit count](../reference/language.en.md#format-an-integer-as-a-string) to print `packet=0007 flags=0x0a delta=-003`. The packet shrank from 64 bytes to 61, a change of −3. The call `decimal_i64_padded(-3, 3)` pads the number to three digits, then adds the minus sign.

The [module](../../src/standard/num_format.ceru) uses a 21-byte fixed array. This leaves room for 20 digits, enough for the largest `u64` in decimal, plus a minus sign. For a negative input, it adds one before negating, converts to `u64`, then adds one to the magnitude. This also handles `-9223372036854775808`. Starting at the end of the array, the function writes each remainder as a digit, fills in any leading zeros and adds `-` for a negative value. It borrows the written portion to create the string once.

The [execution tests](../../tests/modules/integer_format.rs) check the following results with the array heap limit set to zero.

| Operation | String heap limit and result |
| --- | --- |
| Print the smallest signed and largest unsigned inputs in succession with no padding | Both fit with a 20-byte limit. With 19 bytes, execution stops while formatting the smallest signed value and preserves the earlier hexadecimal output. |
| Pad `-3` to 20 digits | The result takes 21 bytes including the sign. With 20 bytes, execution stops while creating the string and preserves all earlier output. |
| Request fewer than 0 or more than 20 digits | The call returns `None` even with a zero-byte limit. |

[Compare the time with one concatenation per digit](../../experiments/timing/README.en.md#formatting-integers).

When loading a saved IR or VM image, Cerune checks the text of each standard module. For images containing an earlier `std:num::format`, [rebuild the image from the original source](../reference/cli.en.md#run-a-saved-program) with v0.14.0.

## Choosing shared constants

Cordette schedules reminders in minutes. Whitebase displays nanosecond measurements in milliseconds or microseconds. Both need fixed ratios, so [`std:time::units`](../../src/standard/time_units.ceru) provides them without reading a clock. Each app chooses its own scheduling cutoff or display rules.

The [standard constants](../reference/language.en.md#standard-module-constants) use ordinary `pub const` declarations. Both Quantelia's angle calculations and Nerune's random sampling can use [`F64_TAU`](../../src/standard/math_constants.ceru) for a turn of 2π radians. The random number algorithm specifies its own modulus of 2147483647, even though that value also happens to be the largest `i32`.

[`std:num`](../../src/standard/num.ceru) uses [`std:ascii`](../../src/standard/ascii.ceru) to recognize digits and the minus sign and [`std:num::limits`](../../src/standard/num_limits.ceru) to check integer ranges. Use `emit-ir` to inspect the [defining expression and reference locations](constants.en.md).

`std:num::limits` contains only integer constants so programs using integer limits can be saved as IR and VM images. To use [floating-point limits](../../src/standard/num_float_limits.ceru), import `std:num::float::limits`.

Rebuild [saved IR and VM images](owned-routes.en.md) containing the previous `std:num` from source. The loader checks embedded modules against the bundled sources, and the earlier module body no longer matches.

## Where to implement a change

Try the [stock example](../../examples/lookup_field.ceru) with Cerune v0.13.0 from the repository root.

```sh
cerune run examples/lookup_field.ceru --array-heap-limit 0 --string-heap-limit 0
cerune emit-ir examples/lookup_field.ceru
```

| Goal | What determines the behavior |
| --- | --- |
| Continue after a malformed warehouse number | The application's `match` chooses what to print and whether to continue. It could also end the report early. |
| Parse numbers and find rows with the same key | Bundled Cerune functions parse and search. Use `emit-ir` to inspect their comparisons and loops. |
| Evaluate arguments and borrow a slice | The [language reference](../reference/language.en.md) defines the rules. Compare the output order of functions computing arguments and the location of an invalid slice across routes. |
| Limit memory for arrays and strings | The caller sets limits at startup. The executor checks them on allocation. This example runs with both limits set to 0 B. |
| Verify the stock totals | Compare the full scan in `scan` with the totals for the range found by `equal_range`. Warehouses 11 and 12 both have a net change of zero, with zero and two transactions respectively. |

In the v0.14.0 development build, try [five ways to total the same six movements](../../examples/inventory/README.en.md). Use `fold` to carry a count and total to the next row. To display matching rows later, keep them in an array with `filter`. For the three rows of warehouse 10, this example needs a [dynamic array limit](inventory-paradigms.en.md) of 96 bytes.

### Changing I/O, checks and builds

Use these examples from the v0.13.0 compiler to find the code that handles each operation.

| Goal | Implementation and check |
| --- | --- |
| Display a prompt before waiting for input | The [line input example](../../examples/stdin/lines.ceru) uses the built-in statements `print("line>");` and `flush();` before calling `io::read_line(64)`. The [executor](../../src/runtime/input.rs) checks the 64-byte limit including the line ending. [`std:io`](../../src/standard/io.ceru) returns `Line` for a line and `End` at end of input. |
| Continue after a failed check | In the [midpoint example](../../examples/modules/checks.ceru), calling `check_midpoint(0.4, 0.2)` makes [`test::check(left <= right)`](../../src/standard/test.ceru) return `Err`. The `?` operator passes the error to the caller, which prints the reason `Condition` and tries the next case. |
| Measure the effect of compile-time evaluation | The [packet size example](../../examples/packet_sizes.ceru) uses `const fn packet_size` to build the table `[4, 4, 4, 8]` at compile time. The [benchmark](../../experiments/timing/README.en.md#looking-up-a-packet-size-or-computing-it-on-each-call) compares lookup time with the time to call the same function at runtime. |
| Select transformations and a target | When you run `project build native count` for the [counter](../../examples/project/Cerune.toml), `--profile baseline` goes from MIR to LIR directly. With `--profile inspect`, the build also saves the intermediate SSA and its mappings. Choose the OS and CPU with `--target`. |
| Grant access to a destination | Build Cerune with `--features tls` for the [HTTPS example](secure-clients.en.md). At launch, the operator supplies the address and transfer limits for `checks` with `--tcp-config`. |
| Locate a failing expression | Run the [overflow example](runtime-diagnostics.en.md) with `--diagnostic-format runtime-v1`. Standard output contains three lines. Standard error reports `integer-overflow` and the location of `limit + 1`. Record events with `--trace stop.jsonl`, then use `cerune debug-trace stop.jsonl` to compare the [source location in the `stop` event](observability.en.md). |

When reorganizing code as proposed in [#103](https://github.com/Cerune-Lang/Cerune/issues/103), check operation order too. The [standard input tests](../../tests/standard_input.rs) check that HIR, MIR, SSA and the VM flush before the first read and perform zero reads if the flush fails.

### Proposed warnings and checks

In the midpoint example, the caller can already continue after `test::check` fails. The following proposals and tests would help decide what to add in [#742](https://github.com/Cerune-Lang/Cerune/issues/742).

| Use | Proposed responsibilities and tests |
| --- | --- |
| Application warnings | The runtime writes messages from the application to standard error through `std:io`. After `print(7);`, issue a warning and trigger division by zero. Check that standard output retains `7` and that a reader can identify both the warning and the CLI stop diagnostic. |
| Logging | The application selects fields and a runtime profile might send warnings and more severe events to a file. Test whether the runtime can report the reason and bytes written if permission is missing or space runs out during a write. |
| Assertions that stop execution | The language would require one evaluation of the condition. The runtime would stop on a false result. Compare output up to the stop across HIR, MIR, SSA and the VM. Check that the diagnostic and trace identify the same expression. |
| Attributes and conditional compilation | Consider deferring these while `--target` and Cargo features suffice. If applications need to mark Windows-only code in the source, decide whether Linux builds should type-check it. |

[Go’s `log/slog`](https://pkg.go.dev/log/slog) evaluates arguments even when it discards the event. [Rust’s `debug_assert!`](https://doc.rust-lang.org/std/macro.debug_assert.html) always undergoes type checking and optimized builds skip execution by default. In a Cerune prototype, put a function call in the argument or condition. Have it print one line and count the lines under each setting.

## Deciding what to publish

- The language specifies types, evaluation order, ownership and stop locations. Try reusable operations in ordinary Cerune first. Put functions that ship with the compiler in [bundled standard modules](../../src/modules.rs), as with `bytes::find` from [searches in Git and ELF data](runtime-roadmap.en.md). Keep service-specific authentication and CI decisions in the application. To let users choose a library version independently, distribute it with [`project pack`](project-core.en.md#share-a-library-as-one-file).
- Use `snake_case` for functions and `UpperCamelCase` for types. Place inputs before limits and tolerances. Specify units, ranges, borrow duration, copies and values available after failure. Test empty inputs and values on either side of a limit. For an external operation, document grants, partial success, cleanup after cancellation and which fields appear in traces.
- When changing a [previously published declaration](standard-modules.en.md#check-calls-and-types-from-previous-releases), record how old programs behave, the replacement call and how long the old name will work. Check the ABI version for changes to the arguments and results exchanged by generated code and its runtime. Load old files to test [saved programs](owned-routes.en.md). The scope and duration of v1.0.0 support are under [review for #498](https://github.com/Cerune-Lang/Cerune/issues/498).
