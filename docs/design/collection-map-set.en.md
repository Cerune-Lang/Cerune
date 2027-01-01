# Looking up stock changes with a map and a set

[日本語](collection-map-set.ja.md) · [Standard library](standard-library.en.md) · [Passing an array range](slice-parameters.en.md) · [Hash tables](collection-hash.en.md)

**v0.14.0 development build**

Warehouse 11 has no records. Warehouse 12 received two items and shipped two. The net change is zero in both cases. Run the [inventory example](../../examples/inventory_map.ceru) to see which warehouse had activity.

```sh
cerune run examples/inventory_map.ceru
```

```text
[10, 4, 12]
(10, true, Some{value: (3, 9)})
(11, false, None{})
(12, true, Some{value: (2, 0)})
```

The first line lists the warehouse IDs in the set. The six records arrived in the order `10, 4, 12, 10, 12, 10`, so three IDs remain in order of first occurrence. Each following line shows an ID, whether the set contains it, and the `(record count, net change)` from the map. A missing key yields `None`.

## Choosing what to store

```cerune
import "std:collections::map" as dict;
import "std:collections::set" as set;

stock: dict::Map<u64, (i64, i64)> = dict::empty::<u64, (i64, i64)>();
seen: set::Set<u64> = set::empty::<u64>();
print(dict::get(borrow stock, 11u64));
print(set::contains(borrow seen, 11u64));
```

| Operation | [Map `Map<K, V>`](../../src/standard/collections_map.ceru) | [Set `Set<T>`](../../src/standard/collections_set.ceru) |
| --- | --- | --- |
| Look up | `dict::get(borrow stock, id)` returns `Option<V>`. `dict::position(borrow stock, id)` returns an `Option<i64>`, counting from zero within the range | `set::contains(borrow seen, id)` returns `bool` |
| Insert | `dict::try_insert(borrow stock, id, totals, limit)` | `set::try_insert(borrow seen, id, limit)` |
| Remove | `dict::remove(borrow stock, id)` | `set::remove(borrow seen, id)` |
| Check an existing array | `dict::is_valid(borrow stock)` | `set::is_valid(borrow seen)` |

On success, `try_insert` returns the updated collection in `Ok`. `remove` returns the resulting collection directly. Both preserve the original. You can edit the result of an update or a lookup independently, even when the values contain arrays.

## Inserting a key twice

`limit` is an `i64` that caps the number of distinct keys. With `[10, 4, 12]` and a limit of 3, you can still update the totals for 10 at the first position. The set retains its order. Removing 4 and inserting it again gives `[10, 12, 4]`. Removing a missing key returns a copy with all entries intact.

`try_insert` checks the following conditions in order. Errors carry an [`InsertError` from `std:collections`](../../src/standard/collections.ceru) in `Err`.

| Condition | Result |
| --- | --- |
| `limit` is less than the current length, including any negative limit | `InvalidLimit` |
| `key != key`, as with floating-point `NaN` | `InvalidKey` |
| A key matches under `==` | Keep the first key and its position. In a map, replace its value |
| A new key would exceed the limit | `Full` |
| Otherwise | Append the entry |

Change `collect(3)` to `collect(2)` in the example. Warehouse 12 is the third distinct key, so `?` returns the error to the caller and `main` prints `Full{}`. You can also use `match` to inspect the original collection, raise the limit and retry.

## Queries and registration keys

[The symbol lookup example](../../examples/symbol_keys.ceru) stores a name and line number in each `Symbol`. The two definitions of `add` occur on line 7 of `a.ceru` and line 12 of `b.ceru`.

| Question | Operation | Result |
| --- | --- | --- |
| Where is this particular definition? | `dict::get(borrow files, second)` | `b.ceru` matches both the name and the line number. |
| Which definition has this name and came first? | `dict::get_by(borrow files, "add", fn named)` | `a.ceru` comes first in insertion order. |
| Where is it in the array? | `dict::position_by(borrow files, "add", fn named)` | `Some{value: 0}`. The first item in the borrowed range has index 0. |
| Does either of the first two rows have that name? | `set::contains_by(borrow rows[0 .. 2], "add", fn named)` | `true`. Searching for the exact line 12 definition with `contains` gives `false`. |

For a query of type `Q`, the predicate has type `fn(K, Q) -> bool`. Each search evaluates the query expression once and passes each key and the query to the predicate in order. It stops at the first `true`. With no match, a map returns `None` and a set returns `false`. If evaluation stops inside the predicate, the diagnostic identifies the failing expression and preserves prior output.

## Building from an array

`dict::try_index_by(borrow rows[0 .. 3], fn name_of, 2)` calls `fn(T) -> K` once per visited row in order. The first occurrence determines the position and the key itself. Later occurrences update the value. In the example, `add` stays first and its line number becomes 12. `set::try_collect(borrow rows, 3)` compares all four rows by both name and line number and keeps the first occurrence of each distinct row, in the order 7, 3, 12.

1. A negative limit returns `InvalidLimit` before the first row. An empty input with a nonnegative limit gives an empty collection.
2. After computing a key, the operation returns `InvalidKey` if `key != key`. An existing key can be updated even at capacity. When the first key is `-0.0`, inserting `0.0` preserves its original sign.
3. If a new key exceeds the limit, the operation returns `Full` after computing that key. The original input remains available on error.

The first insertion reserves space for the smaller of the input length and the limit. Repeated keys can leave spare capacity. Each row searches the keys in insertion order, so the number of comparisons grows quadratically when all keys are distinct. A batch avoids copying the entire table on every update. The [batch measurements](../../experiments/timing/README.en.md#verify-batch-insertion-with-whitebase) compare run time and array storage with repeated calls to `try_insert`.

## Using existing arrays

`Map<K, V>` is an alias for `[Entry<K, V>]` and `Set<T>` for `[T]`. An `Entry` has two fields, `key` and `value`. A `for` loop reads entries in array order. Array equality (`==`) also compares order.

- Key comparisons use `==`. `-0.0` and `0.0` match and the first sign is retained. Strings compare by UTF-8 bytes.
- Starting with `empty` and using the operations above preserves unique keys. When importing an array or editing keys directly, check the intended range once with `is_valid`. It returns `false` for duplicates or a key unequal to itself, and `true` for an empty range.
- For example, given `ids: [i64; 2] = [3, 3];`, `set::is_valid(borrow ids)` returns `false`. For an inferred declaration such as `ids: = [3, 3];`, supply the type argument as in `set::is_valid::<i64>(borrow ids)`.
- The development build scans from the start. A lookup makes at most `n` key comparisons and `is_valid` makes at most `n(n+1)/2`. Each update copies the result. For sorted input, try the [binary search example](../../examples/lookup_field.ceru) too.

For `n` fixed-size keys and values, `empty` takes constant time and space. Lookup takes linear time in the worst case. Insertion and removal also need time and storage proportional to the number of entries in the result. Removal uses [`without_at(borrow items, index)`](../../src/standard/collections.ceru). It skips the given zero-based position within the range and copies all entries for an out-of-range index. Comparing strings and copying nested arrays also depend on the lengths of their contents.

## Observing array storage

```sh
cerune emit-sources examples/inventory_map.ceru
cerune emit-ir examples/inventory_map.ceru
cerune run examples/inventory_map.ceru --array-heap-limit 0
```

The first command shows the bundled functions. In the second, look for `array.allocate-elements` and the element width in bytes. The last command stops with `allocation-limit-exceeded` at `array_append` in `std:collections::map` because the first entry already needs storage. When only the key limit is reached, the caller receives `Full` and can continue.

The [standard module tests](../../tests/modules/collection_map_set.rs) compare HIR, MIR, SSA, the VM and saved IR and VM programs. The [generated program tests](../../tests/dynamic_arrays.rs) compare C, LLVM, QBE, WAT, assembly and Cerune’s own object code. They check `Full` with a two-key limit and the failure location with a zero-byte array budget.

The [array comparison](../../experiments/timing/README.en.md#record-stock-changes-and-look-up-warehouses) records insertion time, lookup time and the minimum array budget for six records in warehouse order and four queries.
