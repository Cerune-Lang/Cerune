# Array transformations, folds and predicates

[日本語](collection-transform.ja.md) · [Standard library](standard-library.en.md)

Use `map` to keep each result in input order, or [`map_rows`](#weigh-each-parcel-by-borrowing-its-record) to borrow one record at a time. A `fold` carries a result from one element to the next. To [return the first error](#returning-the-first-error), use `try_fold` with your own accumulator and error types. The functions in `transform` below are available in the v0.14.0 development build.

## Individual results and the total

The [parcel example](../../examples/parcel_totals.ceru) adds 50 g of wrapping to each box and includes a 100 g crate in the total. In v0.13.0, use a `for` loop to add each batch’s weight to the running total. To display the individual weights as well, use `map` to keep them in an array and `fold` to add them up.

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

Use `import "std:collections::transform" as transform;` to load [the array functions](../../src/standard/collections_transform.ceru). Use `borrow` with fixed or dynamic arrays. For example, `borrow batches[1 .. 3]` selects the second and third batches.

| Function | Operation and result | Result for an empty slice |
| --- | --- | --- |
| `map<T, U>(borrow items: [T], apply: fn(T) -> U) -> [U]` | Pass each item to `apply` by value and collect the results in order | An array of type `[U]` with length and capacity zero |
| `map_rows<T: Record, U>(borrow items: [T], apply: fn(borrow T) -> U) -> [U]` | Let `apply` borrow each record and collect the results in order | An array of type `[U]` with length and capacity zero |
| `fold<T, A>(borrow items: [T], initial: A, step: fn(A, T) -> A) -> A` | Pass the result of `step(previous, item)` to the next call | The initial value `initial` |
| `fold_rows<T: Record, A>(borrow items: [T], initial: A, step: fn(A, borrow T) -> A) -> A` | Pass the previous result and a borrowed row to `step` | The initial value `initial` |
| `try_fold<T, A, E>(borrow items: [T], initial: A, step: fn(A, T) -> res::Result<A, E>) -> res::Result<A, E>` | Pass each item by value and return the final accumulator in `Ok` or the first `Err` | `Ok` with the initial value |
| `try_fold_rows<T: Record, A, E>(borrow items: [T], initial: A, step: fn(A, borrow T) -> res::Result<A, E>) -> res::Result<A, E>` | Borrow each row and return the final accumulator in `Ok` or the first `Err` | `Ok` with the initial value |
| `try_zip_fold<L, R, A>(borrow left: [L], borrow right: [R], initial: A, step: fn(A, L, R) -> A) -> res::Result<A, LengthMismatch>` | Combine values at matching positions and return the result in `Ok`. Unequal lengths give `Err` | `Ok` with the initial value if both slices are empty |
| `filter<T>(borrow items: [T], matches: fn(T) -> bool) -> [T]` | Collect the items for which `matches(item)` returns `true`, in input order | An array of type `[T]` with length and capacity zero |
| `any<T>(borrow items: [T], matches: fn(T) -> bool) -> bool` | Return `true` on the first match, otherwise `false` | `false` |
| `all<T>(borrow items: [T], matches: fn(T) -> bool) -> bool` | Return `false` on the first failed test, otherwise `true` | `true` |

```cerune
weigh: = fn [wrapping: i64](batch: Batch) -> i64 {
    return batch.boxes * (batch.grams_per_box + wrapping);
};
weights: = transform::map(borrow batches, weigh);
print(weights);
print(transform::fold(borrow weights, crate_weight, fn add));
```

`weigh` captures the wrapping weight when the closure is created. It takes a `Batch` and returns an `i64`, so `map` returns an array of type `[i64]`. The named function `fn add` takes the running total and the next weight and returns the new total. The accumulator type `A` could also be a tuple tracking both a count and a weight. [Function values](../reference/language.en.md#passing-functions-as-values) accept numbers, `bool`, strings, tuples, records and enums as arguments and results. To pass an array as part of an element, give the record an array field, as in `type Row { data: [i64] }`.

### Choosing the operation for a fold

To find the heaviest parcel, compare the maximum so far with the next weight. In the v0.14.0 development compiler, pass the standard library function `max` to `fold` as a [specialized function value](generic-functions.en.md#function-values-with-explicit-types-and-lengths).

```cerune
import "std:collections::transform" as transform;
import "std:math" as math;

weights: = [500u64, 550u64, 400u64];
print(transform::fold(borrow weights, 0u64, fn math::max::<u64>));
```

The type of `fn math::max::<u64>` is `fn(u64, u64) -> u64`. The maximum goes from `0` to `500`, then `550`, then `550` again. The program prints `550`. All weights are nonnegative, so `0u64` works as the starting value. For an empty array, `fold` returns that starting value.

## Checking execution order and memory use

In `parcel_totals.ceru`, the callbacks for `map` and `fold` receive the elements by value, one at a time in input order. Equal elements get a call each. An empty slice makes zero calls. In this example `map` finishes all three calls before `fold` starts. A failure such as division by zero stops at the failing expression and preserves earlier output.

The [implementation](../../src/standard/collections_transform.ceru) creates an empty array with `array_empty::<U>()`, then reserves one slot per input before the first call. The three `i64` slots cost 24 bytes. Copying the return value requires another 24 bytes while the original array is still live. Change `--array-heap-limit` when running `parcel_totals.ceru` to see both allocations.

| Array budget | Result |
| --- | --- |
| 23 bytes | Prints the loop total, then stops at `array_reserve(results, size)` |
| 47 bytes | Converts all three batches, then stops while copying `return results` |
| 48 bytes | Prints all three lines |

Both stops report `allocation-limit-exceeded`. Run `cerune emit-ir examples/parcel_totals.ceru` and look for `array.reserve` and `array.allocate-elements` to see the instructions for reserving and copying storage.

For n elements, `map` and `fold` each call their callback n times. With constant-time callbacks and copies, both take O(n) time. `map` uses O(n) slots. `fold` with a numeric total needs O(1) extra space. When an element or intermediate result is a record containing a dynamic array, passing it by value also copies that array. Include its length in the estimate.

The [order and failure tests](../../tests/modules/collection_transform.rs) compare IR, MIR, SSA, each SSA optimization and the VM. They also run `parcel_totals.ceru` and `parcel_limits.ceru` from saved IR and VM images. The [code generation tests](../../tests/dynamic_arrays.rs) compare the 48-byte and 47-byte cases using the available tools for C, LLVM, QBE, WAT, x86-64 assembly and object files.

The [timing example](../../experiments/timing/README.en.md#summing-the-weights-of-32-shipments) checks that both paths give 52,800 g for 32 shipments before measuring elapsed time. The results include reserving storage and copying the return value of `map`.

## Weigh each parcel by borrowing its record

In the [shipping manifest example](../../examples/parcel_weights.ceru), `type Parcel { weights: [i64] }` represents one parcel. The array holds the weight of each item in grams. The second parcel weighs 100 + 150 + 200 + 100 = 550 g.

```sh
cerune run examples/parcel_weights.ceru --array-heap-limit 112 --call-depth-limit 2
```

`transform::map_rows(borrow parcels, fn weigh)` calls `weigh` once per parcel in input order and returns `[500, 550, 500]`. An empty slice makes zero calls. The opening loop and the final `fold` both add the 100 g crate and print `1650`.

Both `map` and `map_rows` borrow the input slice. The callback in `map` takes each item by value, including a copy of the array inside each `Parcel`. The constraint `T: Record` in `map_rows` accepts named records such as `Parcel`. The function `fn weigh(borrow parcel: Parcel) -> i64` reads the original array for the duration of the call. If the callback returns a record containing an array, [the result owns a copy of that array](../../tests/modules/collection_transform.rs).

The [array storage test](../../tests/dynamic_arrays.rs) runs the same three parcels through HIR, MIR, SSA and the VM. The table gives the minimum `--array-heap-limit` for each version of this example. The eight item weights occupy 8 × 8 = 64 bytes. The three parcel weights occupy 3 × 8 = 24 bytes.

| Version to run | Array budget | Where execution stops with one byte less |
| --- | --- | --- |
| End after the first `print(total);` | 64 bytes for the input | `array_copy([250, 250])` in the third parcel |
| Run `map_rows` as written | 64 for input + 24 for results + 24 for the returned copy = 112 bytes | `return results` after all three calls |
| Change `map_rows` to `map` and `borrow parcel: Parcel` to `parcel: Parcel` | 64 for input + 24 for results + 32 to copy the second parcel = 120 bytes | `items[index]` when passing the second parcel |

Each stop reports `allocation-limit-exceeded`. With an 87-byte limit, the original example prints the first `1650`, then stops at `array_reserve(results, size)` before the first call to `weigh`.

With n parcels holding m items in total, this example calls `weigh` n times and reads each of the m weights once. An empty parcel still adds a 0 g entry to the manifest. [Reading and updating records](../../experiments/timing/calls.en.md#reading-and-updating-records) shows how to measure the memory the VM allocates while reading records.

`map_rows` keeps a result for each row. Use [`try_fold_rows`](#returning-the-first-error) to carry a running total and return the first `Err`. In either function, division by zero in the callback stops execution at that expression and preserves prior output.

## Get the same total from batch records and two columns

The [rows and columns example](../../examples/parcel_columns.ceru) weighs the same five boxes twice, first from batch records and then from two columns. Each weight already includes the wrapping. Both HIR and the VM start with the 100 g crate and print the following three lines.

```sh
cerune run examples/parcel_columns.ceru --array-heap-limit 40
cerune run-vm examples/parcel_columns.ceru --array-heap-limit 40
```

```text
1650
Ok{value: 1650}
Err{error: {left_len: 3, right_len: 2}}
```

- On line 1, `fold_rows` reads one record per batch. Each `Batch` has a `weights: [i64]` field. The type of `weigh_batch` is `fn(i64, borrow Batch) -> i64`. It takes the total by value and borrows the batch for reading. For the first batch it adds 100 + 250 + 250 = 600 g without copying `[250, 250]`.
- On line 2, `try_zip_fold` pairs each box count with the weight per box at the same position. The type of `weigh_group` is `fn(i64, u8, i64) -> i64`. It takes the running total, count and weight by value. The first pair gives 100 + 2 × 250 = 600 g. The final total goes in the `value` field of `Ok`.
- On line 3, `borrow weights[0 .. 2]` selects only two weights for three counts. The function calls `weigh_group` zero times. The `error` field of `Err` holds a `LengthMismatch` record. Its `left_len` and `right_len` fields give the lengths of the selected slices as `i64` values.

Add `import "std:result" as res;` at the top of the file and replace the last `print` with this code to extract the lengths and print `(3, 2)`.

```cerune
result: res::Result<i64, transform::LengthMismatch> =
    transform::try_zip_fold(borrow counts, borrow weights[0 .. 2], crate_grams, fn weigh_group);
match result {
    res::Result::<i64, transform::LengthMismatch>::Ok { value: grams } => { print(grams); },
    res::Result::<i64, transform::LengthMismatch>::Err { error: lengths } => {
        print((lengths.left_len, lengths.right_len));
    },
}
```

The arguments to `try_zip_fold` are evaluated from left to right. If the right slice extends past the end of the array, execution stops before evaluating the initial value. With valid slices, `try_zip_fold` receives the initial value and function value before comparing lengths. For equal lengths it calls `step` once per pair in order. A failure such as division by zero during a step stops at that expression and preserves earlier output.

With constant-time steps and copies, both folds take O(n) time for n batches. Comparing lengths takes O(1) time. In this example `weigh_batch` visits each box as well, so m boxes across n batches take O(n + m) time.

A numeric total takes O(1) extra space. The two columns are read directly, without building an array of pairs. The only array heap storage in the example holds the five weights in the batch records, at 8 bytes per `i64` for 40 bytes total. Both folds pass the initial value and running total by value. Include the cost of copying any dynamic arrays in the accumulator or column elements.

## Returning the first error

A fold can check its input as it computes a total. Have `step` return the next accumulator in `Ok` or details of the offending element in `Err`. Both `try_fold` and `try_fold_rows` visit the selected slice from left to right. They return the first `Err` unchanged, so the caller can decide how to proceed.

The [element count example](../../examples/shape_product.ceru) checks the axis lengths first. A negative length immediately returns its position and value. When all lengths are nonnegative, any zero makes the total zero. Only when every length is positive does the example check that the product fits in `i64` before each multiplication.

```cerune
start: = Scan { axis: 0, has_zero: false };
scan: Scan = transform::try_fold(borrow dims, start, fn inspect)?;
```

The step has type `fn(Scan, i64) -> Checked<Scan>`. The alias `Checked<Scan>` expands to `res::Result<Scan, ShapeError>`, so the compiler infers `ShapeError` for `E`. The `?` operator extracts the value in `Ok` or passes the `Err` on to the caller of `element_count`.

```sh
cerune run examples/shape_product.ceru --array-heap-limit 0
```

| Input (M is the largest `i64`) | Result | Reason |
| --- | --- | --- |
| `[2, 3]` | `Ok` with 6 | 2 × 3 |
| `[]` | `Ok` with 1 | The product starts at 1 |
| `[M, 2, 0]` | `Ok` with 0 | The zero length lets the program skip multiplication |
| `[M, 2, 0, -3, -4]` | `NegativeDimension` | The check stops at zero-based axis 3 with length −3 |
| `[2, 3, M, 2]` | `ProductOverflow` | At axis 2, the program returns the position, partial product and length before computing 6 × M |

### Borrowing rows that contain arrays

The [layer example](../../examples/layer_chain.ceru) uses `try_fold_rows` to pass one layer at a time to `connect`. Its parameters are `(chain: Chain, borrow layer: Layer)`. It compares the output count of the previous layer with the input count required by the next layer.

```sh
cerune run-vm examples/layer_chain.ceru --array-heap-limit 216
```

```text
(0, 2, 3)
(1, 3, 1)
Ok{value: {layers: 2, width: 1, parameters: 13}}
(0, 2, 3)
(1, 4, 1)
Err{error: {index: 1, expected: 3, actual: 4}}
```

Each tuple gives the index within the slice, the input count and the output count. The last two layers connect as 2 → 3 → 1. Starting at the first of all four layers reveals a mismatch at index 1. That layer expects four inputs, so the fold returns `Err` before reaching the last two layers.

The four layers contain a total of 27 `f64` parameters, using 216 bytes of dynamic array storage. To pass rows by value, change `try_fold_rows` to `try_fold` and `borrow layer: Layer` to `layer: Layer`. Copying the largest row takes another 9 × 8 bytes, so a limit of 288 bytes gives the same results. Both folds pass the accumulator by value. Include the cost of copying any dynamic arrays it contains.

### Returned errors and runtime stops

Arguments evaluate from left to right. An out-of-bounds slice stops execution at the slice before evaluation of the initial value. Division by zero in `step` stops at the division and preserves prior output. The `ProductOverflow` above is a value the program returns after its own check before multiplication. The [tests](../../tests/modules/try_fold.rs) check the failing expression, prior output and results after saving and reloading programs.

## Find parcels over 500 g

The [weight limit example](../../examples/parcel_limits.ceru) checks five parcels weighing `[500, 550, 700, 480, 550]` grams. A function that returns `true` when an item meets a condition is called a predicate. Here `over_limit` captures the 500 g limit when it is created and checks whether the weight exceeds that limit.

```sh
cerune run examples/parcel_limits.ceru --array-heap-limit 48 --call-depth-limit 2
```

```text
[550, 700, 550]
true
false
```

| Question | Function | Weights passed to the predicate in grams |
| --- | --- | --- |
| Which weights exceed the limit? | `filter` | 500, 550, 700, 480, 550 |
| Is at least one parcel over the limit? | `any` | 500, 550 |
| Are all parcels over the limit? | `all` | 500 |

Each function calls the predicate once per item it visits, starting at the beginning of the slice. `filter` keeps both 550 g parcels. To find their positions in the input, pass the same predicate to [`positions_if`](../../src/standard/collections_select.ceru).

`any` and `all` return as soon as they know the answer. This is called short-circuit evaluation. For example, even if the predicate prints a message for 700 g, `any` finishes at the first 550 g parcel, before reaching that message. An empty slice contains zero matches, so `any` returns `false`. It also contains zero counterexamples, so `all` returns `true`.

### Space for the selected weights

The current `filter` grows its working array when a match needs a free slot. It reserves one slot at first. When full, it grows to twice the number of used slots plus one, capped at the number it would need if all remaining items matched. The return value holds a copy of just the matches. Editing it leaves the input intact.

In this example, set `--array-heap-limit` to 7 or 23 to stop at `array_reserve` immediately after testing the first 550 g parcel or the 700 g parcel, respectively. A limit of 47 stops at the copy in `return results` after all the tests. The three working slots and the three returned slots cost 8 bytes each. With 48 bytes the program prints all three lines.

An empty `filter` result and the booleans from `any` and `all` need zero result slots. Passing a record to the predicate still copies any dynamic arrays it contains. The [tests](../../tests/modules/collection_transform.rs) check where execution stops and what has printed when the budget runs out during that copy, while appending a match, or while copying the return value.

## Check a borrowed line without testing the final newline

[Repolarium](https://github.com/Cerune-Lang/Repolarium/blob/ae17b666408fb1ae5c7fcb3a880c1bd5a73a7ea5/src/revision.ceru) checks that a line from Git contains 40 or 64 lowercase hexadecimal digits followed by a newline. After checking that the last byte is LF, use `all` to check the remaining bytes.

```cerune
import "std:collections::transform" as t;

fn digit(b: u8) -> bool {
    return (48u8 <= b && b <= 57u8) || (97u8 <= b && b <= 102u8);
}

fn valid(borrow line: [u8]) -> bool {
    n: = array_len(line);
    if n != 41 && n != 65 { return false; }
    if line[n - 1] != 10u8 { return false; }
    return t::all(borrow line[0 .. n - 1], fn digit);
}
```

Checking the length first makes an empty line safe to inspect. `digit` accepts `0` through `9` and `a` through `f`. An uppercase `A` in the second position ends the check after two calls. A wrong length or final byte takes zero calls.

In a development build we compared this version with the original loop on 676 inputs, varying the length, all 256 possible first bytes and several middle and final bytes. HIR, MIR, SSA and VM agreed on every result. Both versions can borrow a slice of a fixed array with a zero-byte array heap. When `main` calls `valid` directly, the loop needs a call depth of 2. Calling `digit` through `all` takes 4. A [four-digit test](../../tests/modules/collection_transform.rs) shows which bytes are read and how often the predicate runs. Repolarium uses the loop with v0.12.0.

## Omitting the initial value of an empty array

[The Git status example](../../examples/repolarium/status.ceru) uses `array_empty::<u8>()` for the child process's empty standard input. This gives the same zero length and zero capacity as `array_repeat::<u8>(0u8, 0)`. [The byte search example](../../examples/repolarium/search.ceru) uses the empty array both as input and as a search pattern.

A function declared as `fn empty_files() -> [Change]` can use `return array_empty::<Change>();`. This saves the work of filling in a dummy path and change type. Before migrating, check that the compilers used by CI and your users understand the new spelling.

`array_repeat::<T>(read(), 0)` calls `read()` once. Keep any reads or output that the program relies on. See the [initializer evaluation tests](../../tests/dynamic_arrays.rs) for an example with a zero count.

## Rebuilding saved IR and VM images

When [loading an image](../reference/cli.en.md#run-a-saved-program), Cerune compares the embedded standard module sources with those bundled with the compiler. The new functions change the text of `std:collections::transform`. If an image saved by an earlier development build includes this module, the loader asks you to rebuild it.

Use the original `.ceru` file, choose a new output name and check the result. `--include-sources` embeds the full source text in the image.

```sh
cerune build vm examples/parcel_columns.ceru --include-sources -o parcel_columns.new.vm.json
cerune run-image vm parcel_columns.new.vm.json
```

To try IR, replace `vm` with `ir` in both commands. Both images show the 1,650 g total and the result for columns of unequal lengths.

## Migrating declarations named `array_empty` from v0.13.0

In the v0.14.0 development compiler, `array_empty` names the built-in function that creates an empty array. If you used that name for a function, constant or type parameter, rename the declaration and its uses together.

Suppose your v0.13.0 `library.ceru` contains `pub fn array_empty<T>(x:T) -> T { return x; }`. It returns its argument unchanged, so `identity` describes what it does.

| File | Name in v0.13.0 | After renaming |
| --- | --- | --- |
| `library.ceru` | `pub fn array_empty<T>(x:T) -> T` | `pub fn identity<T>(x:T) -> T` |
| `app.ceru` | `lib::array_empty::<i64>(8)` | `lib::identity::<i64>(8)` |

Keep `import "./library.ceru" as lib;`. The call still returns `8`. The compiler checks the names in an imported file when it loads the file. Even if `app.ceru` only prints `42`, the diagnostic for the old name points to `library.ceru:1:8`. See the tests for [imported declarations](../../tests/modules/collection_transform.rs) and [local declarations](../../tests/dynamic_arrays.rs).
