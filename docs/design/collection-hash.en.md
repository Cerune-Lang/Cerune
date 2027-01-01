# Hash tables and key equality

[日本語](collection-hash.ja.md) · [Maps and sets](collection-map-set.en.md) · [Borrowing a named record](borrowed-records.en.md) · [Implementation](../../src/standard/collections_hash.ceru)

**v0.14.0 development build** A hash table computes a starting slot from a key and compares keys from there to find a row. This works well for tasks such as looking up declarations many times by name. Import the module with `import "std:collections::hash" as hash;`.

## Values and lookups

| Purpose | Construction | Lookup |
| --- | --- | --- |
| Find a declaration by name in a `HashMap<K, V>` | `try_index_by(borrow rows, fn name_of, ops, limit)` extracts each key from a row | `get(borrow index, name)` returns `Option<V>` |
| Keep each name once in a `HashSet<K>` | `try_collect(borrow uses, ops, limit)` uses each element as a key | `contains(borrow names, name)` returns `bool`. `position(borrow names, name)` returns the insertion index as `Option<i64>` |

A map stores the set of keys in `index.keys` and the rows in `index.values`. The pair `index.keys.items[i]` and `index.values[i]` forms one entry. For repeated keys, the table keeps the first key and position and the map takes the latest row. Iterating over `items` gives first-seen order even when hashes collide.

## Two functions for a key type

`hash::keys(fn h, fn same)` combines a `fn(K) -> u64` and a `fn(K, K) -> bool` into a `KeyOps<K>`. The table stores this pair and uses it for both construction and lookup. For example, to group warehouse numbers by their last digit, `same` can compare remainders modulo 10 and `h` can return that remainder.

- Define `same` so that each key equals itself, reversing the arguments keeps the same result and equality is transitive.
- Equal keys must have equal hashes. When different keys have the same hash, the table calls `same` to distinguish them. Both functions should give consistent results for the same inputs throughout the lifetime of the table.
- `hash::string_keys()` computes 32-bit FNV-1a over every UTF-8 byte in order and widens the result to `u64`. String `==` checks the full contents, including embedded NULs and distinct byte sequences that look alike.

## Matching references to declarations

The [symbol index example](../../examples/symbol_index.ceru) reads three declarations in the order `add`, `size`, `add`. The aliases `res` and `col` refer to `std:result` and `std:collections`. The function `name_of` returns the `name` of a declaration.

```cerune
res::Result::<hash::HashMap<string, Declaration>, col::InsertError>::Ok { value: index } = hash::try_index_by(borrow rows, fn name_of, hash::string_keys(), 2) else {
    print("index failed");
    return;
};
print(index.keys.items);
print(hash::get(borrow index, "add"));
print(hash::get(borrow index, "unused"));
```

```sh
cerune run examples/symbol_index.ceru
```

```text
["add", "size"]
Some{value: {name: "add", line: 12}}
None{}
unused
```

The first entry is still `add`, now at line 12 instead of line 7. Looking up `unused` returns `None`. Finally, the program collects the referenced names into a set and prints `unused`, the only reference missing from the map.

## Evaluation order and failure

1. The `limit` counts distinct keys. A negative value returns `Err{error: InvalidLimit{}}` immediately. Empty input and a nonnegative limit yield an empty table.
2. Read rows in input order. A map calls `key_of` once per row. A set uses the element itself. If `same(key, key)` is false, the operation returns `Err{error: InvalidKey{}}`. One example is comparing a `f64` NaN with itself using `==`.
3. On the first valid key, let `c` be the smaller of the input length and the limit. Allocate `2 * c` search slots. Each contains `-1` for a vacancy or an index into `items`. When there are slots, call `h(key)` once and start at the remainder modulo the slot count. Advance one slot after a mismatch, wrapping to the first slot after the last.
4. A match uses the existing entry. A new key beyond the limit returns `Err{error: Full{}}`. At limit zero, the first key is checked against itself, then the operation returns `Full` before hashing it.

These three errors belong to `InsertError` in `std:collections`. The operation discards the partial table and preserves the input. If a call or an allocation stops execution, you can inspect the failing expression and the output produced up to that point.

## Lookup time and array capacity

Assume `n` rows, `k` stored keys, and constant time for key operations and value copies. Initializing the slots takes `O(c)` time and the arrays use `O(c)` capacity. With uniformly distributed starting slots, lookup takes `O(1)` time on average and construction takes `O(c + n)` on average. When every key starts at the same slot, lookup can take `O(k + 1)` and construction `O(c + n × (k + 1))`. For strings and values containing arrays, account for the bytes hashed and elements copied as well.

Queries with `borrow index` read the existing arrays. A successful `get` returns a row by value. For few keys or frequent additions and removals, consider the [map and set with linear search](collection-map-set.en.md). The [warehouse measurements](../../experiments/timing/README.en.md#look-up-each-warehouse-four-times) illustrate how the number of keys and collisions affect these costs.

## Checking stored keys

If you assemble a table from arrays, `is_valid_set(borrow names)` or `is_valid_map(borrow index)` checks slot counts and indices, lookup of every stored key at its own row, uniqueness and the map's row count. Pairwise checks of stored keys bring the total to `O(c + k²)`. These checks cover the stored keys. Test the equality rules for new inputs when writing the functions.

A [test case](../../tests/modules/collection_hash.rs) treats keys of the same parity as equal but uses each number itself as its hash. In a four-slot table, `1` goes into slot 1 and `3` into slot 3. Both are reachable at their own slots, yet `is_valid_set` returns `false` because the keys compare equal. Using the remainder modulo 2 as the hash lets the second odd key find the first during insertion.
