# Passing an array range to a function

[日本語](slice-parameters.ja.md) · [Borrowing named records](borrowed-records.en.md)

`sum(borrow readings[1 .. 3])` reads `readings[1]` and `readings[2]` for the duration of the call. The same function declaration accepts a fixed array such as `[i64; 3]` or a dynamic array such as `[i64]`.

```cerune
fn sum(borrow values: [i64]) -> i64 {
    mut total: i64 = 0;
    for (value: infer in borrow values) { total = total + value; }
    return total;
}
fn keep(borrow values: [i64]) -> [i64] { return array_copy(values); }

mut readings: [i64] = array_copy([10, 20, 30]);
print(sum(borrow readings[1 .. 3]));       // 50
saved: [i64] = keep(borrow readings[1 .. 3]);
readings[1] = 90;
print(saved);                             // [20, 30]
```

Run the [range example](../../examples/dynamic_arrays/slice_argument.ceru) to see `50` and `[20, 30]`. HIR passes a reference to the backing elements and two absolute offsets. Before reading an element it checks the index against the selected length, then adds the starting offset. For a fixed array, `emit-ir` shows the source binding and element count in `array.borrow-fixed`. The [fixed array example](../../examples/dynamic_arrays/fixed_slice_argument.ceru) uses zero bytes of the dynamic array budget to read its input and 16 bytes to save two `i64` elements.

| Operation | Rule |
| --- | --- |
| `borrow readings` | Pass the whole named array. Its elements stay owned by the caller throughout the call. |
| `borrow packet.body.bytes[2 .. 4]` | Borrow two elements of the dynamic array `bytes` in `packet.body`. Assign a new value to `packet` after the call or loop. |
| `borrow readings[first .. end]` | Evaluate `first`, then `end`, once each. Check `0 <= first <= end <= array_len(readings)`. Equal bounds give an empty slice. |
| `values[i]`, `array_len(values)` | Index zero selects the first element in the range. Reading `values[2]` from a two-element slice stops at the index expression even if the backing array has more elements. |
| `borrow values[a .. b]` | Forward part of the received range, with both bounds relative to that range. |
| `array_copy(values)`, `array_copy_range(values, a, b)` | Create an array that owns the selected elements. The caller can store it in a variable or field or return it. |
| `array_append(values, item)` (development) | Return a new array containing the borrowed range followed by one item. An empty range gives `[item]`. |

The borrow starts when the caller selects the source and lasts through the call. The type checker identifies a write to that array in a bound or a later argument. Several arguments may read the same array. Earlier arguments retain their side effects, and the caller can reassign the array after the function returns.

### Appending to a borrowed range (v0.14.0 development build)

```cerune
fn extend(borrow values: [i64], item: i64) -> [i64] {
    return array_append(values, item);
}
data: = array_copy([90, 10, 20, 30, 99]);
print(extend(borrow data[2 .. 4], 40));
```

The result is `[20, 30, 40]`. The original five items and the three result items coexist, so they need `(5 + 3) × 8 = 64` bytes of dynamic array storage. With `--array-heap-limit 63` execution stops at `array_append`. The [regression tests](../../tests/dynamic_arrays.rs) also cover narrowing a borrowed range and appending nested arrays.

### Search only the active routes (v0.14.0 development build)

The [route example](../../examples/dynamic_arrays/borrowed_fields.ceru) uses `type LinkId = i64;` to name the type of a location ID. The three slots in `graph.edges` hold `1 → 2`, `2 → 3` and `2 → 1` in that order. `graph.length` tells us how many routes are active. Here we search the first two slots. The last slot still holds a deleted route.

```cerune
print(scan(borrow graph.edges[0 .. graph.length], 2, 3));
print(search(borrow graph.edges[0 .. graph.length], 2, 3));
print(search(borrow graph.edges[0 .. graph.length], 2, 1));
print(search(borrow graph.edges, 2, 1));
```

The `for` loop in `scan` checks the two endpoints of each route and returns the index of the first match. `search` passes the same test as a function to `position_if` in `std:collections::search`. Both find `2 → 3` at index 1. Looking for `2 → 1` gives `None{}` among the two active routes and `Some{value: 2}` across all three slots.

The selected field sets the limit on the range. If `g.left` and `g.right` each hold two elements, `borrow g.left[1 .. 2]` gives access only to `g.left[1]`. The range in `borrow g.left[1 .. 3]` exceeds the length of `left`, so the caller reports a range error before entering the function.

To try the example on the published v0.13.0 release, omit the alias declaration and replace each remaining `LinkId` with `i64`. Add `edges: = graph.edges;` before the first `print` and replace all four occurrences of `borrow graph.edges` with `borrow edges`.

### See where a field is read

Find the first `.edges` in each listing. The numbers may change between compilations.

```sh
cerune emit-ir examples/dynamic_arrays/borrowed_fields.ceru
cerune emit-mir examples/dynamic_arrays/borrowed_fields.ceru
cerune emit-bytecode examples/dynamic_arrays/borrowed_fields.ceru
```

| Sample output | What to look for |
| --- | --- |
| `array.borrow-fixed(%graph@30.edges, 3)` | `graph.edges` supplies the array. The range check uses its capacity of three slots. |
| `array.borrow_fixed %1.edges` | MIR selects the field in local `%1`. The line ends with the original expression’s node number and byte range. |
| `array.borrow-fixed 0.edges 3` | The VM reads `edges` from slot 0. |

A direct borrow saves the copy of `edges` into a new local. Reading `graph.length` and passing `graph` by value can still involve copies. To replay the example, [save it as an IR or VM image](owned-routes.en.md#borrow-a-fixed-array-field).

For Rust callers, the development versions of `ir::ExprKind::BorrowFixed` and `bytecode::InstructionKind::BorrowFixed` list `ir::FixedField` entries from outermost to innermost in `path`. MIR uses `Operation::BorrowFixed { source, path }`. LLVM’s `Instruction::BorrowFixed` uses a `path` of field numbers. Use an empty path for a whole variable. WAT’s `Module::uses_fixed_field_views` is `true` for programs that borrow a fixed array field. Other values may occupy the bytes before the array, so WAT records the data location and length in dedicated space in the caller’s frame.

### Read values from a selected row

In the [row example](../../examples/dynamic_arrays/indexed_slice.ceru), each `Row` holds a dynamic array named `values`. The function `index()` prints `7` and returns row number `0`. The function `count` returns the length of the borrowed array.

```cerune
rows: = [Row { values: array_copy([2, 3]) }];
print(count(borrow rows[index()].values));
for (v: infer in borrow rows[0].values[0 .. 1]) { print(v); }
```

For `borrow rows[index()].values[lo() .. hi()]`, the caller evaluates the subscript once, checks it, and reads the length from the selected array. An invalid index stops at that subscript. Otherwise the caller evaluates `lo()` and `hi()` once each, in order, and checks the range before the next argument. The owner `rows` stays read-only from the first subscript through the call or loop.

| Source | Array storage | Operation |
| --- | ---: | --- |
| `count(borrow rows[index()].values)` | 16 bytes | Read the original two elements |
| `selected: = rows[index()].values;` | 32 bytes | Keep the original and a copy |

Run `cerune run examples/dynamic_arrays/indexed_slice.ceru --array-heap-limit 16`. It prints `7` from the subscript, `2` for the length and `2` for the first element. In `emit-ir`, follow the call to `index`, the read of the selected array and its `array_len`. You can also borrow a dynamic array element directly as `borrow cells[i]`.

On both v0.13.0 and the v0.14.0 development build, when an index selects a row holding a fixed array, first bind the array to a local with `fixed: = rows[i].fixed;` and then call `count(borrow fixed)`. If the row itself is a fixed array, use `fixed: = rows[i];`.

### Execution checks

- With only the 24 bytes used by the three input elements, `sum` must return 50. The independent two-element copy in `keep` requires another 16 bytes.
- Invalid bounds stop before subsequent arguments or the function body execute. An invalid relative index in the callee stops at the indexing expression. Compare the output preceding each stop.
- Show ownership per argument, range checks, relative indexing and explicit copies in HIR. Execute the same cases through MIR, SSA, the VM, generated C, LLVM, QBE, WAT, assembly and Object.
