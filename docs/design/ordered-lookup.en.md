# Find all deliveries in the same minute

[日本語](ordered-lookup.ja.md) · [Standard library](standard-library.en.md)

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

The [search tests](../../tests/modules/ordered_lookup.rs) check 308 slice and key combinations. The [stock tests](../../tests/modules/field_lookup.rs) reload saved IR and bytecode and check totals, failure locations and output before a stop.
