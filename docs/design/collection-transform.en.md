# Weighing and totaling parcels

[日本語](collection-transform.ja.md) · [Standard library](standard-library.en.md)

The [parcel example](../../examples/parcel_totals.ceru) adds 50 g of wrapping to each box and includes a 100 g crate in the total. A loop can add each batch’s weight directly to the running total. To display the individual weights as well, use `map` to keep them in an array and `fold` to add them up.

```sh
cerune run examples/parcel_totals.ceru --array-heap-limit 48 --call-depth-limit 2
```

```text
1650
[500, 550, 500]
1650
```

The first line comes from the loop. The second shows the weights returned by `map`. The third comes from `fold`, which starts with the 100 g crate and adds the next weight to the previous total. Carrying a result forward from the first element to the last is called a left fold.

| Batch | Boxes and contents per box | Weight from `map` | Running total in `fold` |
| --- | --- | --- | --- |
| 1 | 2 boxes of 200 g | 2 × (200 + 50) = 500 g | 100 + 500 = 600 g |
| 2 | 1 box of 500 g | 1 × (500 + 50) = 550 g | 600 + 550 = 1,150 g |
| 3 | 2 boxes of 200 g | 2 × (200 + 50) = 500 g | 1,150 + 500 = 1,650 g |

## Choosing the function to pass

Use `import "std:collections::transform" as transform;` to load [both functions](../../src/standard/collections_transform.ceru). Use `borrow` with fixed or dynamic arrays. For example, `borrow batches[1 .. 3]` selects the second and third batches.

| Function | Call for each element | Result for an empty slice |
| --- | --- | --- |
| `map<T, U>(borrow items: [T], apply: fn(T) -> U) -> [U]` | Collect each `apply(item)` result in input order | An array of type `[U]` with length and capacity zero |
| `fold<T, A>(borrow items: [T], initial: A, step: fn(A, T) -> A) -> A` | Pass the result of `step(previous, item)` to the next call | The initial value `initial` |

```cerune
weigh: = fn [wrapping: i64](batch: Batch) -> i64 {
    return batch.boxes * (batch.grams_per_box + wrapping);
};
weights: = transform::map(borrow batches, weigh);
print(weights);
print(transform::fold(borrow weights, crate_weight, fn add));
```

`weigh` captures the wrapping weight when the closure is created. It takes a `Batch` and returns an `i64`, so `map` returns an array of type `[i64]`. The named function `fn add` takes the running total and the next weight and returns the new total. The accumulator type `A` could also be a tuple tracking both a count and a weight. [Function values](../reference/language.en.md#passing-functions-as-values) accept numbers, `bool`, strings, tuples, records and enums as arguments and results. To pass an array as part of an element, give the record an array field, as in `type Row { data: [i64] }`.

## Checking execution order and memory use

Each callback receives one element by value at a time, in order. Equal elements get a call each. An empty slice makes zero calls. In this example `map` finishes all three calls before `fold` starts. A failure such as division by zero stops at the failing expression and preserves earlier output.

The [implementation](../../src/standard/collections_transform.ceru) creates an empty array with `array_empty::<U>()`, then reserves one slot per input before the first call. The three `i64` slots cost 24 bytes. Copying the return value requires another 24 bytes while the original array is still live. Change `--array-heap-limit` in the command above to see both allocations.

| Array budget | Result |
| --- | --- |
| 23 bytes | Prints the loop total, then stops at `array_reserve(results, size)` |
| 47 bytes | Converts all three batches, then stops while copying `return results` |
| 48 bytes | Prints all three lines |

Both stops report `allocation-limit-exceeded`. Run `cerune emit-ir examples/parcel_totals.ceru` and look for `array.reserve` and `array.allocate-elements` to see the instructions for reserving and copying storage.

For n elements, each function calls its callback n times. With constant-time callbacks and copies, both take O(n) time. `map` uses O(n) slots. `fold` with a numeric total needs O(1) extra space. When an element or intermediate result is a record containing a dynamic array, passing it by value also copies that array. Include its length in the estimate.

The [order and failure tests](../../tests/modules/collection_transform.rs) compare IR, MIR, SSA, each SSA optimization and the VM. They also run the parcel example from saved IR and VM images. The [code generation tests](../../tests/dynamic_arrays.rs) compare the 48-byte and 47-byte cases using the available tools for C, LLVM, QBE, WAT, x86-64 assembly and object files.

The [timing example](../../experiments/timing/README.en.md#summing-the-weights-of-32-shipments) checks that both paths give 52,800 g for 32 shipments before measuring elapsed time. The results include reserving storage and copying the return value of `map`.

## Omitting the initial value of an empty array

[The Git status example](../../examples/repolarium/status.ceru) uses `array_empty::<u8>()` for the child process's empty standard input. This gives the same zero length and zero capacity as `array_repeat::<u8>(0u8, 0)`. [The byte search example](../../examples/repolarium/search.ceru) uses the empty array both as input and as a search pattern.

A function declared as `fn empty_files() -> [Change]` can use `return array_empty::<Change>();`. This saves the work of filling in a dummy path and change type. Before migrating, check that the compilers used by CI and your users understand the new spelling.

`array_repeat::<T>(read(), 0)` calls `read()` once. Keep any reads or output that the program relies on. See the [initializer evaluation tests](../../tests/dynamic_arrays.rs) for an example with a zero count.

## Migrating declarations named `array_empty` from v0.13.0

In the v0.14.0 development compiler, `array_empty` names the built-in function that creates an empty array. If you used that name for a function, constant or type parameter, rename the declaration and its uses together.

Suppose your v0.13.0 `library.ceru` contains `pub fn array_empty<T>(x:T) -> T { return x; }`. It returns its argument unchanged, so `identity` describes what it does.

| File | Name in v0.13.0 | After renaming |
| --- | --- | --- |
| `library.ceru` | `pub fn array_empty<T>(x:T) -> T` | `pub fn identity<T>(x:T) -> T` |
| `app.ceru` | `lib::array_empty::<i64>(8)` | `lib::identity::<i64>(8)` |

Keep `import "./library.ceru" as lib;`. The call still returns `8`. The compiler checks the names in an imported file when it loads the file. Even if `app.ceru` only prints `42`, the diagnostic for the old name points to `library.ceru:1:8`. See the tests for [imported declarations](../../tests/modules/collection_transform.rs) and [local declarations](../../tests/dynamic_arrays.rs).
