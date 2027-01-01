# Weighing parcels and finding those over the limit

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

Use `import "std:collections::transform" as transform;` to load [the array functions](../../src/standard/collections_transform.ceru). Use `borrow` with fixed or dynamic arrays. For example, `borrow batches[1 .. 3]` selects the second and third batches.

| Function | Operation and result | Result for an empty slice |
| --- | --- | --- |
| `map<T, U>(borrow items: [T], apply: fn(T) -> U) -> [U]` | Collect each `apply(item)` result in input order | An array of type `[U]` with length and capacity zero |
| `fold<T, A>(borrow items: [T], initial: A, step: fn(A, T) -> A) -> A` | Pass the result of `step(previous, item)` to the next call | The initial value `initial` |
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

Each callback receives one element by value at a time, in order. Equal elements get a call each. An empty slice makes zero calls. In this example `map` finishes all three calls before `fold` starts. A failure such as division by zero stops at the failing expression and preserves earlier output.

The [implementation](../../src/standard/collections_transform.ceru) creates an empty array with `array_empty::<U>()`, then reserves one slot per input before the first call. The three `i64` slots cost 24 bytes. Copying the return value requires another 24 bytes while the original array is still live. Change `--array-heap-limit` in the command above to see both allocations.

| Array budget | Result |
| --- | --- |
| 23 bytes | Prints the loop total, then stops at `array_reserve(results, size)` |
| 47 bytes | Converts all three batches, then stops while copying `return results` |
| 48 bytes | Prints all three lines |

Both stops report `allocation-limit-exceeded`. Run `cerune emit-ir examples/parcel_totals.ceru` and look for `array.reserve` and `array.allocate-elements` to see the instructions for reserving and copying storage.

For n elements, `map` and `fold` each call their callback n times. With constant-time callbacks and copies, both take O(n) time. `map` uses O(n) slots. `fold` with a numeric total needs O(1) extra space. When an element or intermediate result is a record containing a dynamic array, passing it by value also copies that array. Include its length in the estimate.

The [order and failure tests](../../tests/modules/collection_transform.rs) compare IR, MIR, SSA, each SSA optimization and the VM. They also run both parcel examples from saved IR and VM images. The [code generation tests](../../tests/dynamic_arrays.rs) compare the 48-byte and 47-byte cases using the available tools for C, LLVM, QBE, WAT, x86-64 assembly and object files.

The [timing example](../../experiments/timing/README.en.md#summing-the-weights-of-32-shipments) checks that both paths give 52,800 g for 32 shipments before measuring elapsed time. The results include reserving storage and copying the return value of `map`.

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

## Migrating declarations named `array_empty` from v0.13.0

In the v0.14.0 development compiler, `array_empty` names the built-in function that creates an empty array. If you used that name for a function, constant or type parameter, rename the declaration and its uses together.

Suppose your v0.13.0 `library.ceru` contains `pub fn array_empty<T>(x:T) -> T { return x; }`. It returns its argument unchanged, so `identity` describes what it does.

| File | Name in v0.13.0 | After renaming |
| --- | --- | --- |
| `library.ceru` | `pub fn array_empty<T>(x:T) -> T` | `pub fn identity<T>(x:T) -> T` |
| `app.ceru` | `lib::array_empty::<i64>(8)` | `lib::identity::<i64>(8)` |

Keep `import "./library.ceru" as lib;`. The call still returns `8`. The compiler checks the names in an imported file when it loads the file. Even if `app.ceru` only prints `42`, the diagnostic for the old name points to `library.ceru:1:8`. See the tests for [imported declarations](../../tests/modules/collection_transform.rs) and [local declarations](../../tests/dynamic_arrays.rs).
