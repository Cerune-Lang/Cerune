# Give a type a name that describes its use

[日本語](type-aliases.ja.md) · [Choosing types](type-choices.en.md) · [Language reference](../reference/language.en.md#types)

With the Cerune v0.14.0 development compiler, count parcels heavier than 500 g. Save this as `weights.ceru`. Running `cerune run weights.ceru` prints `2`.

```cerune
type Mass = i64;
type Batch<T> = [T];
type Predicate<T> = fn(T) -> bool;

fn above_limit(weight: Mass) -> bool {
    return weight > 500;
}

fn count(borrow weights: Batch<Mass>, test: Predicate<Mass>) -> i64 {
    mut n: = 0;
    for (weight: Mass in borrow weights) {
        if invoke(test, weight) {
            n = n + 1;
        }
    }
    return n;
}

weights: = [500, 600, 700];
print(count(borrow weights, fn above_limit));
```

## Reading the parameters

| Type in the source | Type used for checking | Use in the example |
| --- | --- | --- |
| `Mass` | `i64` | Weights in grams. The count excludes parcels weighing exactly 500 g. |
| `Batch<Mass>` | `[i64]` | `borrow` lets the function read all three weights during the call. |
| `Predicate<Mass>` | `fn(i64) -> bool` | A function decides whether to count a weight. |

`Mass` and `i64` name the same type. An `i64` value can go straight into a `Mass` parameter. To convert a number, write `convert<Mass>(12u8)`. With `Mass(12u8)`, the compiler looks up a function named `Mass`.

To catch a mix-up between grams and kilograms before execution, declare `type Grams { value: i64 }` and `type Kilograms { value: i64 }` as in the [warehouse and parcel ID example](type-choices.en.md).

## Type arguments and visibility

- Supply `T` in `type Batch<T> = [T];` at the point of use. Use every parameter in the target. Write out each type with a concrete name or a parameter in place of `infer`.
- Declare constraints on the record, enum or function that uses the alias. For example, given `type Reader<T> = fn(borrow T) -> i64;`, a function that [borrows a record](generic-functions.en.md#borrowed-records-and-required-operations) can specify `T: Record` and accept a parameter `read: Reader<T>`.
- A module containing `pub type Batch<T> = [T];` in `batch.ceru` lets another file write `import "./batch.ceru" as w;` and refer to `w::Batch<i64>`. A public alias requires public types in its target. Names in the target resolve in the declaring file.
- With `type Boxed = Cell<i64>;`, you can construct the record `Cell<T>` as `Boxed { value: 3 }`. An enum alias works in constructors and `match` patterns. For `type BoxedOf<T> = Cell<T>;`, specify the type in the constructor as in `BoxedOf::<i64> { value: 3 }`.

## Follow the name and its use

```sh
cerune emit-sources weights.ceru -o weights.json
cerune emit-ir weights.ceru
cerune run-vm weights.ceru
```

In `weights.json`, `type_aliases` lists each declaration in order. Each entry gives the `name`, `public` flag, locations of the name (`definition`) and right-hand side (`target`), and each direct use (`uses`). A location identifies a `file` and counts UTF-8 bytes from `start` up to but excluding `end`. For example, `Batch<Mass>` contributes a use to each of `Batch` and `Mass`. In Rust, `modules::Compilation::type_aliases()` gives access to the declarations and their uses.

The compiler expands the target before type inference. The IR represents a weight as `i64`. Changing the name for the same type preserves function specializations, value copies, loan lifetimes, call depth and conditions for stopping. The [parcel example](../../examples/parcel_types.ceru) passes the same predicate to a loop and to `filter`. If you also need the selected weights, `filter` allocates an array for them.

For example, `type Pair<T> = (T, T);` used as `Pair<i64>` gives two `i64` elements. When the alias introduces that tuple type, both saved IR and VM trace the elements to the first and second `T` on the right-hand side. The alias usage list still points to `Pair<i64>`. See the [nested example and checks](../../src/ir/image/tests/tuples.rs).

Rust code constructing [`ast::AppliedType`](../../src/ast.rs) directly needs to supply the new `tuple_span` field. Use `Some` with the source range including the parentheses for a written tuple type. Use `None` for a regular generic type or an inferred tuple.

## Checks in the development build

A cycle such as `type A = [B]; type B = A;` produces a diagnostic at the reference before a value is created. Nesting `type Pair<T> = (T, T);` repeatedly can make the expanded type grow rapidly. The current [expansion code](../../src/modules/resolve/aliases.rs) resolves up to 16 declarations at once and applies the parser's nesting limit to expanded types. It copies up to 65,536 type nodes and 4 MiB of names per compilation. A limit diagnostic points to the site requesting expansion.

The [regression tests](../../tests/modules/type_aliases.rs) compare IR with the underlying type spelled out at the same offsets, check visibility across files and run saved IR and VM programs.
