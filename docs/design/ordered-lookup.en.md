# Find a range of matching keys by binary search

[日本語](ordered-lookup.ja.md) · [Standard library](standard-library.en.md)

Use `equal_range` to find an integer in a sorted array. Use `equal_range_by` to compare items such as records with a lookup key. Both functions belong to `std:collections::ordered`.

## Find all deliveries in the same minute

The [delivery example](../../examples/ordered_lookup.ceru) records each arrival minute and weight at the same index in two arrays. Both lengths use the constant `COUNT`. The goal is to total the weight of the deliveries in minute 10.

```cerune
import "std:collections::ordered" as ordered;

const COUNT: i64 = 6;
minutes: [u16; COUNT] = [9, 10, 10, 10, 12, 14];
weights: [i64; COUNT] = [9, 4, 3, 8, 1, 2];
(first, end): = ordered::equal_range(borrow minutes, 10u16);
```

Pass `equal_range` an ascending sequence of integers and a key of the same type, here `u16`. The returned pair of `i64` indices describes the half-open range `[first, end)`. The number of matches is `end - first`.

| Borrowed range | Key | Result | Meaning |
|---|---|---|---|
| `minutes` | 10 | `(1, 4)` | The weights 4, 3 and 8 in `weights[1 .. 4]` total 15 kg |
| `minutes` | 11 | `(4, 4)` | Zero matches. Inserting at index 4 preserves the order |
| `minutes[2 .. 5]` | 10 | `(0, 2)` | Index 0 starts the borrowed range. The matches occupy indices 2 and 3 in the original array |
| `minutes[2 .. 2]` | 10 | `(0, 0)` | An empty range has insertion index 0 |

## Run the example and follow the comparisons

```sh
cerune run examples/ordered_lookup.ceru --array-heap-limit 0 --call-depth-limit 2
```

```text
(1, 4)
15
(4, 4)
(0, 2)
```

The [implementation](../../src/standard/collections_ordered.ceru) first calls [`lower_bound`](../../src/standard/collections.ceru) to find the first index with a value at least as large as the key. A second binary search starts there and finds the first value greater than the key. For minute 10, the searches visit indices 3, 1, 0 and then 3, 5, 4. Direct comparisons also work for `18446744073709551615u64` because the key stays unchanged.

Each search halves the remaining range, giving O(log(n + 1)) comparisons for n items. The caller supplies the items in ascending order. Borrowing the fixed arrays in this example uses zero bytes of array heap. A top-level call needs a depth limit of 2 because `equal_range` calls `lower_bound` while its own call is active.

Cerune evaluates the start and end in order and checks the range before evaluating the key. With three items, `borrow a[1 .. 4]` stops with `array-range-out-of-bounds` at that expression.

## Look up stock movements by warehouse

The [stock example](../../examples/lookup_field.ceru) takes warehouse numbers separated by `、`. It locates each separator with `split::range` and passes the original text and byte offsets to the [integer parser](integer-parsing.en.md). It sums the matching slice and checks the result against a scan of every row.

```sh
cerune run examples/lookup_field.ceru --array-heap-limit 0 --string-heap-limit 0
```

Warehouse 11 has no records. Warehouse 12 received two items and shipped two. Both net totals are zero, so the example prints the row count too. For `未定` and the oversized number, it reports the byte positions in the request and continues with the next field.

The [search tests](../../tests/modules/ordered_lookup.rs) check both functions on 308 slice and key combinations. The [stock tests](../../tests/modules/field_lookup.rs) reload saved IR and bytecode and check totals, failure locations and output before a stop.

## Look up source lines by name

The [name lookup example](../../examples/symbol_lookup.ceru) starts with the five entries from the [sorting example](../../examples/symbol_order.ceru) in name order. Each `Symbol` contains a name and a line number. The declaration `type Line = i64;` gives line numbers a readable type name. To look up `size`, supply just the name.

In `equal_range_by<T, K>(borrow items: [T], key: K, compare: fn(T, K) -> i64) -> (i64, i64)`, `T` is the element type and `K` is the key type. Here `T` is `Symbol` and `K` is `string`. The function `by_name` reads the name from the record and calls [`compare` from `std:string::order`](../../src/standard/string_order.ceru) to compare UTF-8 bytes.

```cerune
fn by_name(symbol: Symbol, key: string) -> i64 {
    return order::compare(symbol.name, key);
}

(first, end): = ordered::equal_range_by(borrow symbols, "size", fn by_name);
print((first, end));
for (symbol: Symbol in borrow symbols[first .. end]) {
    print(symbol.line);
}
print(ordered::equal_range_by(borrow symbols, "remove", fn by_name));
```

```sh
cerune run examples/symbol_lookup.ceru --array-heap-limit 0 --string-heap-limit 0 --call-depth-limit 3
```

```text
(3, 5)
3
10
(3, 3)
```

| Array indices | Name | Source lines | Comparison with `size` |
| --- | --- | --- | --- |
| 0, 1 | `add` | 7, 12 | Negative |
| 2 | `append` | 11 | Negative |
| 3, 4 | `size` | 3, 10 | Zero |

Arrange the array so that comparisons against a given key return negative values, then zeros, then positive values. These mean that the item comes before, matches or comes after the key. Keep the ordering consistent throughout the search.

For `size`, the first search visits indices 2, 4 and 3. Index 3 is the first with a nonnegative result. Starting there, the second search visits index 4. No result is positive, so the end index is 5, just past the last element. Both searches can compare the same item. A failure inside the comparator retains the location of the failing expression and the output so far.

The name `remove` would go between `append` and `size`, so its range is `(3, 3)`. An empty slice gives `(0, 0)` with zero comparisons. As with `equal_range`, index 0 means the start of the borrowed slice.

### What a sorted array can do

If you sort the entries once and look them up many times, `first < end` answers the same membership question as a set. For a dictionary from names to source lines, borrowing `symbols[first .. end]` gives you every occurrence of the name in order. Inserting a new name in the middle requires shifting later entries to maintain the order.

The two searches make O(log(n + 1)) comparisons in total. The search borrows the array and passes the current item and key by value for each comparison. In this example `equal_range_by` calls `by_name`, which calls `order::compare`, giving a call depth of 3. Passing a record by value also copies any dynamic arrays inside it. The [copy test](../../tests/modules/ordered_lookup.rs) uses two `i64` values in the row and one in the key. Both comparisons finish with 56 bytes of array storage, covering 24 for the originals, 8 for the key passed to the search and 24 for the comparator arguments.
