# Passing an array range to a function

[日本語](slice-parameters.ja.md)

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
| `borrow packet.body.bytes[2 .. 4]` | Borrow a dynamic array field of a named variable. Assign to the enclosing variable after the call or loop. For a fixed array field, bind it to a local before passing it to a function. |
| `borrow readings[first .. end]` | Evaluate `first`, then `end`, once each. Check `0 <= first <= end <= array_len(readings)`. Equal bounds give an empty slice. |
| `values[i]`, `array_len(values)` | Index zero selects the first element in the range. Reading `values[2]` from a two-element slice stops at the index expression even if the backing array has more elements. |
| `borrow values[a .. b]` | Forward part of the received range, with both bounds relative to that range. |
| `array_copy(values)`, `array_copy_range(values, a, b)` | Create an array that owns the selected elements. The caller can store it in a variable or field or return it. |

The borrow starts when the caller selects the source and lasts through the call. The type checker identifies a write to that array in a bound or a later argument. Several arguments may read the same array. Earlier arguments retain their side effects, and the caller can reassign the array after the function returns.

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

Run `cerune run examples/dynamic_arrays/indexed_slice.ceru --array-heap-limit 16`. It prints `7` from the subscript, `2` for the length and `2` for the first element. In `emit-ir`, follow the call to `index`, the read of the selected array and its `array_len`. You can also borrow a dynamic array element directly as `borrow cells[i]`. Bind a fixed array field or element to a local before passing it to a function.

### Execution checks

- With only the 24 bytes used by the three input elements, `sum` must return 50. The independent two-element copy in `keep` requires another 16 bytes.
- Invalid bounds stop before subsequent arguments or the function body execute. An invalid relative index in the callee stops at the indexing expression. Compare the output preceding each stop.
- Show ownership per argument, range checks, relative indexing and explicit copies in HIR. Execute the same cases through MIR, SSA, the VM, generated C, LLVM, QBE, WAT, assembly and Object.
