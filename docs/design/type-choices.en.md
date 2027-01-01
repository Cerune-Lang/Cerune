# Choosing types for a task

[日本語](type-choices.ja.md) · [Type reference](../reference/language.en.md#types) · [Proposal #763](https://github.com/Cerune-Lang/Cerune/issues/763)

Parcel 12 arrives at warehouse 12. Can the compiler catch a parcel number passed to a function that looks up a warehouse? Start with the first example in Cerune v0.13.0, then consider which tasks could benefit from additional types.

## Catch a mix-up between IDs

Save this as `ids.ceru` and run `cerune run ids.ceru`. Warehouse 12 is at the harbor.

```cerune
type WarehouseId { value: u64 }
type ParcelId { value: u64 }

fn at_harbor(id: WarehouseId) -> bool {
    return id.value == 12u64;
}

warehouse: = WarehouseId { value: 12u64 };
parcel: = ParcelId { value: 12u64 };
print(at_harbor(warehouse));
```

The program prints `true`. Change the last line to `print(at_harbor(parcel));`. The compiler points to `parcel` and reports `expects WarehouseId, found ParcelId`. Each [named product type](product-types.en.md) has its own identity even when the fields match. Wrapping a value in one field serves the purpose of a **newtype**. To check whether the warehouse exists, look it up in a directory.

In the development build, a **type alias** gives an existing type a readable name. With `type Mass = i64;`, a function taking `Mass` accepts an `i64` directly. To catch a mix-up between grams and kilograms, use a dedicated type for each unit as above and a function to convert between them.

Run `cerune run examples/parcel_types.ceru` with the development compiler. In the [parcel selection example](../../examples/parcel_types.ceru), the loop in `count_heavy` and `filter` use the same predicate `heavy` (of type `Predicate<Mass>`). Both check each of the five weights once in input order and find three parcels over 500 g.

For a count alone, `count_heavy` needs just one integer to hold the result. To use the weights later, `filter` returns a `Batch<Mass>` array with the weights in input order, `[550, 700, 550]`. In this example the working array and the returned copy need 48 bytes in total. Append `--array-heap-limit 47` to see the loop print `3` before `filter` stops while [copying the result](collection-transform.en.md#space-for-the-selected-weights).

## Did we record any stock movements?

Run `cerune run examples/lookup_field.ceru` from the repository root. The [inventory example](../../examples/lookup_field.ceru) calls [`equal_range`](ordered-lookup.en.md) on a sorted array of warehouse IDs and compares the results with a full scan. Here are the three requests that parsed as numbers.

| Warehouse | Stock movements | Any records? | Count and net change |
| --- | --- | --- | --- |
| 10 | `4, -3, 8` | Yes | `(3, 9)` |
| 11 | None | No | `(0, 0)` |
| 12 | `2, -2` | Yes | `(2, 0)` |

Warehouses 11 and 12 both have a net change of zero. In the [development example](../../examples/inventory_map.ceru), a **set** `Set<T>` holds each recorded ID once and a **map** `Map<K, V>` stores the count and net change for each ID. Looking up 11 returns `None`. Looking up 12 returns `Some{value: (2, 0)}`.

Sorted arrays support binary search. The development [map and set](collection-map-set.en.md) scan keys in insertion order using `==`. In the [six-record comparison](../../experiments/timing/README.en.md#record-stock-changes-and-look-up-warehouses), reading stored totals took less time and copying updates needed more array storage. A [hash table](collection-hash.en.md) starts a search at a slot computed from the key. The faster choice depends on key distribution and lookup frequency.

The Cerune compiler itself illustrates both uses. Its Rust code uses a map to [associate names with function IDs](../../src/semantic.rs) and a set to [detect repeated enum variants](../../src/sums.rs).

## Follow the contents of a box

A box holds two items, either of which might itself be a box. In `tree.ceru`, each parcel or box occupies one array slot. A box identifies its contents by index.

```cerune
enum Load { Parcel { grams: i64 }, Pair { left: i64, right: i64 } }

fn weight(borrow loads: [Load], i: i64) -> i64 {
    return match loads[i] {
        Load::Parcel { grams: g } => g,
        Load::Pair { left: a, right: b } =>
            weight(borrow loads, a) + weight(borrow loads, b),
    };
}

loads: = [Load::Parcel { grams: 500 }, Load::Parcel { grams: 550 },
          Load::Pair { left: 0, right: 1 }];
print(weight(borrow loads, 2));
```

Run `cerune run tree.ceru`. The box at index 2 holds 500 g at index 0 and 550 g at index 1. The output is `1050`. Change `right: 1` to `right: 0` and the program counts the same parcel twice, printing `1000`. To count each parcel once, record which IDs you have visited.

- With `right: 3`, the access `loads[i]` is out of bounds. With `right: 2`, the box points to itself and execution reaches the [call depth limit](recursion.en.md). Requiring each child index to be nonnegative and smaller than its parent’s index guarantees progress.
- With `Pair { left: Load, right: Load }`, each child contains another complete `Load`. The type checker reports `infinite size`. A design for recursive types needs to specify how to store a child ID or reference and when to release the child.
- During a call, `borrow` lets a function read an [array slice](slice-parameters.en.md) or a [record](borrowed-records.en.md). Storing general references would require rules for updates through two references to one parcel, use after removal, and relocation when the array grows.

## Select the moon emoji in an editor

In the development build, the [moon example](../../examples/scalar_positions.ceru) uses `next` from [`std:string::scalars`](standard-library.en.md) to walk through `"港のCafe\u{301}🌙"`. The first character `港` occupies three bytes, starting with 230. For the moon, `Scalar.start` is 12 and `Scalar.end` is 16. Pass these offsets to `std:string::slice` to extract the four UTF-8 bytes that make up `🌙`.

An editor using zero-based UTF-16 columns selects the same emoji from column 7 up to but excluding column 9. The `e` and the combining mark `\u{301}` each take one code unit, and `🌙` takes two. Counting the whole line with `fold` gives eight Unicode scalar values.

## Choosing operations for a type

A single `Symbol` can answer several questions. Identifying a particular definition requires both name and line number. A search by name can match definitions on different lines. In the v0.14.0 development build the caller can pass a function to say which comparison to use.

| Task | What the type or function specifies | What the example checks |
| --- | --- | --- |
| [Sort by name](../../examples/symbol_order.ceru) | `less: fn(T, T) -> bool` asks whether the left value comes before the right one. | Rows with equal names retain their input order. No value precedes itself. |
| [Look up a sorted range](../../examples/symbol_lookup.ceru) | `compare: fn(T, K) -> i64` orders an item relative to a key. | The signs agree with the sort order and the range includes every duplicate. |
| [Find a definition by name](collection-map-set.en.md#queries-and-registration-keys) | `matches: fn(K, Q) -> bool` tests a query against a key. | The first match ends the search, so later predicates have no effects. |
| [Find parcels containing recalled products](standard-library.en.md#borrowing-both-the-rows-and-the-query) | `matches: fn(borrow T, borrow Q) -> bool` borrows each parcel and the recall list. | Every comparison reuses the same array of recalled codes. Forward search finds the second parcel and reverse search finds the third. |
| [Weigh boxes](collection-transform.en.md#get-the-same-total-from-batch-records-and-two-columns) | `fn(A, borrow T) -> A` borrows one record to update the total. `fn(A, L, R) -> A` receives a pair of values from two columns. | The five weights fit in a 40-byte array budget when the step borrows each row. Unequal columns return both lengths before the first step. |
| Record the latest definition of each name | `key_of: fn(T) -> K` selects the key. Registration compares keys with `==`. | Each key keeps its first position and receives the last matching row. |
| [Find functions and constants](../../examples/symbol_keys_by_type.ceru) | Both `fn key::<Header>` and `fn key::<Constant>` return a file number and a name | Two files declare `tick`. Look up `l::tick` on line 6 and `r::tick` on line 9. |
| [Look up names repeatedly](../../examples/symbol_index.ceru) | `KeyOps<K>` holds `hash: fn(K) -> u64` and `equal: fn(K, K) -> bool` | Equal keys hash alike. Comparing keys resolves collisions at the same slot |

[Numeric constraints](generic-functions.en.md#require-a-numeric-type) such as `Integer` can restrict the accepted types. `Number` also admits floats, so a numerical sort still needs a policy for `NaN`. The compiler points out a wrong parameter count or result type [at the supplied function](generic-functions.en.md#comparator-types-and-diagnostic-locations). Tests with known answers check that sorting and lookup agree.

Sorting takes a single comparison function. A hash table needs a function to choose the starting slot and another to compare keys. Storing both in a `KeyOps<K>` record lets insertion and lookup use the same pair. The compiler checks the required fields and function types. Tests with concrete keys check whether the two functions agree. [Checking stored keys](collection-hash.en.md#checking-stored-keys) illustrates how equal keys can end up in different slots.

If several types store the same information in the same fields, [specialize one function for each type](generic-functions.en.md#function-values-with-explicit-types-and-lengths). In this example `key<T>` reads `row.source` and `row.name`. The `Import` record uses `owner` and `alias`, so the lookup takes `fn import_key`. Choosing `fn key::<Import>` instead produces a diagnostic at `row.source` in the body and identifies the reference that selected `Import`.

The v0.14.0 development compiler lets a record [declare the required operations as fields](generic-functions.en.md#borrowed-records-and-required-operations). `T: Record` restricts the caller to named record types. In the parcel manifest, `BatchOps<T>` declares a count function and a weight function, each of type `fn(borrow T) -> i64`. The compiler can check both operations before the call. They can read the same shipment, including its arrays, on loan.

[`map_rows` weighs each parcel](collection-transform.en.md#weigh-each-parcel-by-borrowing-its-record) using a function of type `fn(borrow T) -> U`. Since `fn weigh` borrows a `Parcel` and returns `i64`, the result is an array of type `[i64]`. When you only need the total, `fold_rows` can add each weight directly.

A return type can also determine an error type. In the [layer example](collection-transform.en.md#borrowing-rows-that-contain-arrays), `fn connect` returns `Check`, an alias for `res::Result<Chain, Mismatch>`. Passing it to `try_fold_rows` fixes `A` to `Chain` and `E` to `Mismatch`. When function types differ and the compiler has source information, a diagnostic names the standard type `std:result::Result`. That name identifies its declaration even if you define an enum called `Result` locally.

Future comparisons with traits or interfaces should ask how a program selects among several candidates, how a caller finds a missing operation and whether a saved program can identify the selected functions.

## When to consider adding a type

These examples compare proposals in [#763](https://github.com/Cerune-Lang/Cerune/issues/763). The last column lists open questions and checks to make before choosing a design.

| Candidate | What works today | Rules or tests to consider |
| --- | --- | --- |
| `char` ([related proposal #675](https://github.com/Cerune-Lang/Cerune/issues/675)) | Use `next` to read one scalar at a time from a `string`. You can also construct a `Scalar` by hand and put the surrogate `55296` (`U+D800`) in `value`. | If a function needs a valid scalar even when the caller starts from an integer, try a conversion to `char` that rejects surrogates and values above `U+10FFFF`. |
| `unit` and `never` | A `-> void` function can return without a value. With `enum Saved { Done }`, pass `Saved::Done {}` to signal success. | A unit type has one value, such as the empty tuple. A never type has no values and can mark a call that never returns. Specify how to check branches and return paths. |
| Traits, interfaces and constraints | [Numeric and record constraints](generic-functions.en.md), explicit selection of functions for a type, and groups of operations in `KeyOps<K>` | Which errors could declarations of the fields an operation reads catch at the call site? Compare diagnostics for ambiguous candidates and runtime cost. |
| `i128`, `u128` and arbitrary precision integers (BigInt) | Adding one to the largest `u64` stops on overflow. Two `u64` fields can hold the high and low halves of 128 bits. | Check carries, signed arithmetic, conversions and calls to external code. For growing integers, specify allocation limits and what survives an allocation failure. |
| Decimal and complex numbers | Measure prices in units of 0.01 to calculate 0.10 + 0.20 as 10 + 20 = 30. A function on records with real and imaginary fields can compute `i × i = -1`. | Try library functions first. Define scale and rounding for decimal arithmetic, precision and comparison for complex values. |
| `f16`, `bf16`, SIMD vectors and tensors | [Parallel computation](compute.en.md) can process arrays. Six entries and two dimensions can represent a 2 by 3 table. | Check rounding to lower precision, accumulator precision, five elements processed four at a time, incompatible dimensions and placement in CPU and GPU memory. |
| Pointers, addresses, layout and alignment | A [call to C](c-ffi-bytes.en.md) can pass four `u8` elements as four contiguous bytes. | Check address width, field offsets and alignment against the external calling and layout rules (ABI). Specify read and write access and who releases the memory. |
| Tasks, channels and shared resources | [Asynchronous I/O](async-io.en.md) uses a `std:task` ticket to collect a child process or TCP result once. | For [general tasks in #676](https://github.com/Cerune-Lang/Cerune/issues/676), test ownership after sending, waiting on a full channel, simultaneous writes and cleanup when completion races with cancellation. |

## Which programming styles to try first

This proposed order for [comparing programming styles in #694](https://github.com/Cerune-Lang/Cerune/issues/694) starts with examples you can run today.

1. **Imperative and procedural, functional and expression-oriented, generic.** In the development [parcel example](collection-transform.en.md), a loop and a combination of `map` and `fold` both give 1,650 g. With a 48-byte array limit the run finishes. At 47 bytes it stops after printing the loop total, while copying the array returned by `map`. Compare callback counts and check that sorting preserves the order of equal keys across element types.
2. **Data-oriented, declarative queries and object-oriented.** Store the inventory in columns and check duplicates and missing IDs in a full scan and a `GROUP BY` query. Warehouse 12 has two records and warehouse 11 is absent. To chain operations, the development [point example](../../examples/point_path.ceru) uses `start.move_right(5)` to call `move_right(start, 5)`. Look for cases where the type should select between operations with the same name.
3. **Concurrency and parallelism, compile-time programming, domain-specific languages and metaprogramming.** Check cleanup after cancellation and which element fails in parallel work. The [packet sizes](../../examples/packet_sizes.ceru) are `[4, 4, 4, 8]` at compile time and runtime. When [generating code from a table](../../experiments/timing/matching_rows.rs), try tracing a diagnostic back to the input cell.

A [syntax profile](syntax-profile.en.md) in the development build selects spellings for `let`, `infer`, blocks, condition parentheses and function bodies. The [inventory tests](inventory-paradigms.en.md) combine all five choices and check that the same types and evaluation order still work and overflow points to the same expression ([#654](https://github.com/Cerune-Lang/Cerune/issues/654)).

For new types, work out expected values by hand. Compare output, external effects in order, stop reasons and source positions on HIR, MIR, SSA, VM and supported [code generation targets](targets.en.md). For unsupported types, require a diagnostic naming the type and location and rule out implicit conversion. Trace [intermediate representations](ir-stages.en.md) back to the source and compare copies, allocations, releases and timings before and after optimization.
