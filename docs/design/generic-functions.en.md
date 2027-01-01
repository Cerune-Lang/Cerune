# Generic functions and type declarations

[日本語](generic-functions.ja.md)

## Syntax

```cerune
fn first<T, const N: i64>(values: [T; N]) -> T {
    return values[0];
}
const COUNT: u8 = 2;
print(first::<string, COUNT>(["日本語", "予備"]));
```

| Parameter or argument | Meaning |
| --- | --- |
| `T` | Type parameter for types such as numbers, `bool`, `string`, tuples, named types, fixed arrays and dynamic arrays |
| `const N: i64` | Positive length parameter usable in `[T; N]` and as an i64 value in the body |
| `::<string, COUNT>` | Supply every argument in declaration order; lengths accept unsuffixed positive integer literals, integer constant names, or enclosing length parameters |
| `pub fn` | Ordinary function visibility; call with `alias::first::<T, N>(values)` |

Type parameter defaults and user-defined traits remain open. Cerune supports [generic enums](sum-types.en.md) and [recursive calls](recursion.en.md). Lengths range from 1 to i64's maximum; using them in arrays also applies existing storage limits. Compute arbitrary length expressions in named constants rather than directly in generic arguments.

## Infer function arguments from values

[generic_inference.ceru](../../examples/generic_inference.ceru) passes the same array twice.

```text
packet: [u8; 3] ──→ count(packet) ──→ match [T; N] ──→ T = u8, N = 3 ─┐
                    count::<u8, 3>(packet) ───────────────────────────┴─→ one function → 3
```

| Call | How Cerune finds the type |
| --- | --- |
| `keep(7u8)`, `keep(packet[2])` | The suffix and the element type both give `u8` |
| [`count(borrow rows[i].values)`](../../examples/dynamic_arrays/indexed_slice.ceru) | For a `Row` with `values: [i64]`, the parameter `borrow values: [T]` gives `T = i64`. The index runs once at runtime. |
| `read(borrow rows[i])` | Given `rows: = array_copy([Row::<u8> { value: 7 }]);`, the element type is `Row<u8>`. A parameter `borrow row: Row<T>` gives `T = u8`. [Both `array_copy_range` and `array_append` also preserve the element type](../../tests/support/generic_inference.rs). |
| `first(names)` | Matching `Pair<string>` against `Pair<T>` gives `T = string` |
| `keep(first(names))` | The inner call resolves to `string` before Cerune checks the outer one |
| `pick((1, true), (2u8, false))` | For two parameters of the same type `T`, matching corresponding elements gives `1` the type `u8`. The same rule applies to nested tuples. |
| `keep(7)` | The number alone needs a type. Write e.g. `keep::<u8>(7)` |
| `same(1u8, 2i64)` | If both parameters require the same `T`, the error points at the second argument and shows both types |

Cerune first collects available types and lengths from the arguments. It can use strings, booleans, numeric suffixes, conversions, typed names, arrays, instantiated types and calls returning a single resolved type name. For example, passing `[7, 8]` to `[u8; N]` determines `N = 2`. Given `type Cell<T> { values: [T] }`, Cerune reads the `values` field of `Cell<u8>` as `[u8]`. If the only clue is the destination type, an arithmetic expression, or a field declared directly with a type like `Pair<T>`, a tuple type or a function type, supply all arguments in declaration order with `::<...>`.

Run `cerune emit-ir examples/generic_inference.ceru`. For each inferred type or length, the `inferred` line gives the file and byte range of the first contributing argument.

## Function values with explicit types and lengths

One generic function can supply an operation for several types. In the v0.14.0 development compiler, write `fn name::<...>` with all types and lengths in declaration order. The caller chooses an operation. The receiving function specifies its parameter and result types.

```cerune
fn column<T: Integer, const N: i64>(index: T) -> i64 {
    return i64(index) % N;
}

read: fn(u8) -> i64 = fn column::<u8, 4>;
print(column::<u8, 4>(6u8));
print(invoke(read, 6u8));
print(invoke(read, 8u8));
```

Number the cells of a grid from zero, left to right across each row. With four columns, cell 6 is in column 2 and cell 8 starts the next row in column 0. The first two calls use the same function, so the program prints `2`, `2`, then `0`.

| Expression | How the compiler determines the type | When the body runs |
| --- | --- | --- |
| `fn column::<u8, 4>` | Choosing `u8` and `4` gives a value of type `fn(u8) -> i64` | When `invoke` calls this function value |
| `column::<u8, 4>(6u8)` | Uses the same type and length | When execution reaches this call |
| `invoke(read, 6u8)` | The type of `read` supplies the input and result types | After evaluating `read` and the argument once each, left to right |

The signature `fn(u8) -> i64` leaves the column count `N` open. Choosing `fn column::<u8, 3>` keeps the type of `read` and changes the last two results to `0` and `2`.

Use a module name for an imported function, as in `fn grid::column::<u8, 4>`. An enclosing function can supply its own type and length parameters. The compiler checks the constraints and the body for each specialization. For example, `fn column::<bool, 4>` fails the `Integer` constraint at `bool` in the reference. The usual [function value rules](../reference/language.en.md#passing-functions-as-values) govern parameter and result types.

Run `emit-ir` on this program. One `instantiate column::<u8, 4>` covers both uses. The `function value` and `specified` entries locate the reference and each generic argument. The `call` entry locates the direct call. Follow `lower function-dispatch` to the `invoke` expression. See [checking a saved function value](owned-routes.en.md#save-a-function-value-with-explicit-generic-arguments).

From Rust, inspect the `generic_arguments` field of [`ExprKind::FunctionRef`](../../src/ast.rs) for the original arguments and `GenericOrigin.calls` for the sites selecting that specialization. When constructing `GenericUse`, set `function_value` to `true` only for a function reference and `inferred` to `true` only for a call with inferred arguments. In declaration order, `argument_spans` point to explicit types and lengths or to the values used for inference.

## Infer input and result types from a function value

```cerune
fn apply<T, U>(f: fn(T) -> U, x: T) -> U { return invoke(f, x); }
fn positive(n: u8) -> bool { return n > 0u8; }
print(apply(fn positive, 7));
```

The signature of `fn positive` gives `T = u8` and `U = bool`. The function `apply` passes `7` to `positive` as a `u8` and returns `true`. Storing the function in a variable gives the same result. A callback of type `fn() -> T` can supply `T` from its result alone. For `fn(T) -> void`, the input determines `T`.

[Looking up a shadowed name](../../examples/lookup_binding.ceru) passes `fn [name: string](entry: Binding) -> bool`. The predicate stores the name once and takes one `Binding` per call. The element type of the borrowed slice and the predicate's parameter both give `T = Binding` in `rposition_if`.

For tuples, generic records and enums, the compiler reads the element types from the declaration. The [inference tests](../../tests/support/generic_callbacks.rs) pass `fn flip(pair: (u8, bool)) -> (bool, u8)` to `apply(fn flip, (7, false))` before the declaration. The literal `7` has type `u8` and the call returns `(false, 7)`. In a second example, `apply((first(), 255), keep(fn read))`, the second argument gives `255` its type `u8`. At runtime `first()` runs before `keep(fn read)`, and each runs once.

For example, pass `(10,id(true))` and `fn read` to `get<T,U>(p:(T,U), f:fn(T)->u8)`. If `read` takes a `u8`, the first item `10` has type `u8`. The second item takes the result type of `id(true)`, which is `bool`. If the v0.13.0 compiler cannot infer a tuple inside a conditional or an array, write the type explicitly as in `(10u8,id(true))`.

The [allocation test](../../tests/dynamic_arrays.rs) puts a dynamic array of two `i64` values in a record `x`. Both `touch(x)` and `invoke(fn touch, x)` need 16 bytes for the original array and 16 for the argument. The dispatcher forwards that copy to the selected function. At a limit of 31 bytes both calls stop at the argument `x` before `touch` can print anything.

In the [sensor example](../../examples/first_alert.ceru), `over(18)` returns a function that remembers a threshold. The only argument `position_if` passes is the reading. Changing the threshold preserves the signature `fn(i64) -> bool`.

The [loop and predicate tests](../../tests/support/generic_callbacks.rs) compare both the readings visited and the results.

| Slice and condition | Readings visited in order | Index in the slice |
| --- | --- | --- |
| First above 18 in the full slice | 17, 19 | 1 |
| Start at the second reading and look for a value above 22 | 19, 23 | 1 |
| First above 26 in the full slice | 17, 19, 23, 20, 26 | No match |

The predicate runs nine times in total. With `cerune run examples/first_alert.ceru --call-depth-limit 1`, execution stops at the `invoke` inside `position_if`. A limit of two allows all three searches to finish. Only the two active source functions count toward this limit. The compiler also generates a helper to select which predicate to call.

### Comparator types and diagnostic locations

`ordered::equal_range_by` compares an element of a sorted array with a search key. Its comparator returns a negative integer for an element before the key, zero for a match and a positive integer for an element after the key. Here `fn less` only answers whether the element comes first, so the result type is wrong.

```cerune
import "std:collections::ordered" as ordered;
fn less(a: i64, b: i64) -> bool { return a < b; }
items: [i64; 3] = [1, 2, 3];
print(ordered::equal_range_by(borrow items, 2, fn less));
```

The v0.14.0 development compiler points to `fn less` on line 4 and reports ``argument `compare` expects fn(i64, i64) -> i64, found fn(i64, i64) -> bool``. For ascending integers, use `ordered::equal_range(borrow items, 2)`, which has an [integer constraint](#require-a-numeric-type) and returns `(1, 2)`. The [symbol table](../../examples/symbol_lookup.ceru) shows how to compare different types, such as a record and a name.

The compiler records the supplied expression's type and position while its bindings are in scope. After resolving the type arguments, it checks that expression against the selected function's parameter, even if another function in the program has the required type. The [editor test](../../tests/support/editor_session.rs) also checks the range after Japanese text and an emoji.

### Pass two functions together to choose a bucket and compare keys

A `KeyOps<K>` record holds two functions that accept the same key type `K`. In this example, the last decimal digit of an integer selects one of ten buckets. The second function compares the full numbers.

```cerune
type KeyOps<K> { equal: fn(K, K) -> bool, bucket: fn(K) -> u64 }
fn same(a: u64, b: u64) -> bool { return a == b; }
fn digit(n: u64) -> u64 { return n % 10u64; }

ops: = KeyOps::<u64> { equal: fn same, bucket: fn digit };
print(invoke(ops.bucket, 11u64) == invoke(ops.bucket, 21u64));
print(invoke(ops.equal, 11u64, 21u64));
```

Both 11 and 21 end in 1, so the first line prints `true`. Comparing the full numbers prints `false`. This lets a lookup distinguish keys that land in the same bucket. Whenever `equal` returns `true` for two keys, `bucket` must return the same number for both.

In the v0.14.0 development build, replace `bucket: fn digit` with `bucket: fn same`. The compiler points to the `fn same` supplied for `bucket` and reports ``field `bucket` expects fn(u64) -> u64, found fn(u64, u64) -> bool``. Omit the `bucket` field and it highlights the entire `KeyOps::<u64> { equal: fn same }` expression with ``missing field `bucket` for type `KeyOps<u64>``. The [diagnostic tests](../../tests/support/generic_callbacks.rs) check that using `fn digit` elsewhere preserves both locations.

## Borrowed records and required operations

In the v0.14.0 development compiler, `T: Record` accepts a named record type. The [parcel manifest example](../../examples/borrowed_operations.ceru) records one shipment by individual weights and another by groups of identical boxes. Both need a parcel count and a total weight. The fields of `BatchOps<T>` specify the functions that calculate them.

```cerune
type BatchOps<T: Record> {
    count: fn(borrow T) -> i64,
    grams: fn(borrow T) -> i64,
}

fn manifest<T: Record>(borrow batch: T, ops: BatchOps<T>) -> (i64, i64) {
    return (invoke(ops.count, borrow batch), invoke(ops.grams, borrow batch));
}
```

- `T: Record` allows the function to read a record through `borrow batch: T`. It accepts `Batch<i64>` and [aliases](type-aliases.en.md) of that type. The compiler checks each field access in the body when it knows the concrete type.
- `fn(borrow T) -> i64` takes a read-only loan of that record and returns an integer. Passing a function that takes the record by value produces a diagnostic where you supply the function.
- The caller selects `fn count::<i64>` and `fn sum_weights` for the first shipment, then `fn count_boxes` and `fn weigh_lots` for the second. The same `manifest` function reads the original arrays and returns `(3, 900)` and `(5, 1200)` respectively.

Run `cerune run examples/borrowed_operations.ceru --array-heap-limit 56`. The three weights occupy 24 bytes and the two pairs of counts and weights occupy 32. A limit of 55 stops execution at the second `array_copy`. The [array usage test](../../tests/dynamic_arrays.rs) checks both results and the stop location.

## Require a numeric type

The `low_bit` function in [generic_constraints.ceru](../../examples/generic_constraints.ceru) returns the lowest bit of an integer.

```cerune
fn low_bit<T: Integer>(bits: T) -> T { return bits & 1; }
print(low_bit(253u8));
```

```text
253u8 ─→ T = u8   ─→ satisfies Integer ─→ low_bit::<u8> ─→ 1
false ─→ T = bool ─→ report the locations of false and Integer
```

| Declaration | Accepted types | Use |
| --- | --- | --- |
| `T: Integer` | Eight integer types from `i8` and `u8` to `i64` and `u64` | Bit operations |
| `T: Float` | `f32` and `f64` | Division with fractional results |
| `T: Number` | All ten types above | `type Range<T: Number>` or `enum Reading<T: Number>` |

These names have special meaning after the colon of a type parameter on a function, record or enum. Cerune checks the constraint name when reading the declaration. Once the arguments resolve, it checks each concrete type against its constraint, then checks the operations in the body. For example, `T: Number` accepts `f32`, but a bitwise `&` in that body still triggers a type error for `f32`.

Use `emit-ir` to follow `constraint T: Integer = u8` back to the constraint declaration and `inferred` back to the contributing argument. Rust code constructing AST values supplies the constraint and location in `GenericParameter.constraint` (or `None`) and the parameters in declaration order in `GenericOrigin.parameters`. User-defined traits and operators remain open.

## Pair two values of the same type

```cerune
type Pair<T> { first: T, second: T }
names: Pair<string> = Pair::<string> { first: "空", second: "海" };
print(names.second);
```

The binding has type `Pair<string>`. The constructor `Pair::<string> { … }` takes two strings. The example prints `海`.

Run `cerune emit-ir` on [generic_pairs.ceru](../../examples/generic_pairs.ceru). Look for `instantiate type Pair<string>` and the source locations of the declaration and each use. Two modules that use the same declaration and resolved arguments share one concrete type. Array lengths written as constants and literals with equal values also share a type.

A record accepts type parameters. To vary a length, pass an array type such as `Pair<[i64; 2]>`. The compiler also specializes functions used in field defaults and types used inside those functions.

## Type checking and value semantics

Parameter names cannot repeat or collide with built-in types, types/functions/constants in the same scope, or import aliases. Value parameters and local bindings cannot shadow generic parameters. Using a type parameter as a value or a length parameter as a type is diagnosed.

Instantiation substitutes parameter, return, and body type annotations, then applies ordinary function checking. A body containing `a + b` may work for i64 but fails for string, which has no concatenation. Use `convert<T>(value)` for conversions to a type parameter. `T(value)` and `T { ... }` are not construction syntax for type parameters.

The compiler checks syntax and generic parameter declarations for every template. It resolves names and checks visibility when loading modules. It generates a function and checks the entire body when it instantiates a template with concrete types or lengths. This includes calls skipped by short circuiting at runtime.

In the opening example, the `const N` parameter of `first<T, const N: i64>` receives an array length. Cerune v0.13.0 lets you compute that length with [`const fn`](constants.en.md) and name the result `COUNT`. The program calls `first::<string, COUNT>` at runtime. To call your own function in a constant initializer, declare it with `const fn` and specify concrete numeric or Boolean types for its arguments and result.

The compiler resolves types and lengths at compile time. A call evaluates its arguments once from left to right. Short-circuiting skips the arguments together with the call. For arguments passed by value and for return values, the receiver can update an array or record independently of the original. A `borrow` parameter reads the original record or a range of the array during the call. The same rules apply to `invoke`. Generic functions preserve the usual rules for immutable string bytes, exact numeric conversions and runtime failures.

## Inspecting function types from Rust

In the v0.14.0 development build, tools that read `ast::TypeRefKind::Function` receive a `FunctionTypeParameter` for each entry in `parameters`. Its `type_ref` holds the previous `TypeRef` and `borrow` gives the position of the optional marker. Add `TypeConstraint::Record` to exhaustive matches on constraints. The `function_type_borrows` field of `parser::SourceSyntax` lets a formatter distinguish `borrow [T]` in a function type from an expression that indexes a variable, `borrow[i]`.

## Specialization and observation

The common frontend instantiates ordinary typed functions before resolving array lengths, lowering sums, checking types, and building Cerune IR. The VM, C, LLVM, QBE, WAT, Windows/Linux assembly, and native objects consume the same instantiated IR.

Instances are reused for the same template and resolved type/length arguments. `[i64; COUNT]` and `[i64; 2]` are equal when COUNT is 2. Named types retain their module identity. Internal `$generic_*` names cannot collide with source identifiers; backends translate unsupported characters and distinguish symbols using function IDs.

```text
; instantiate first::<u64, 2> [definition source=0 bytes=0..72]
;   call [source=0 bytes=100..146]
;   call [source=0 bytes=185..209]
fn %$generic_0_first@0(%values@0: [u64; 2]) -> u64 {
  ...
}
```

IR retains the definition span, concrete arguments, and every call span. Structured IR also retains each type/length argument's source span. A type argument such as `[i64; COUNT]` retains its constant-length reference and remains queryable from the original AST. Body expression spans remain at their definitions, with separate NodeIds for each instance. Type errors include relevant instantiations and call locations; multiple instances sharing the same definition span are listed as candidates. Runtime failures map to the original body expression and preserve prior output. Observation grants no authority to modify running values.

Recursion is supported. Register resolved type/length combinations before processing bodies and reuse pending instances. Process bodies from a queue in registration order without compiler-recursive expansion calls. Calls through used defaults follow ordinary runtime depth checks. A compilation allows at most 256 instances and expansion depth 64. Existing per-type storage limits also apply to unused type arguments.

## Examples and validation

| Example | Checks |
| --- | --- |
| [generic_functions.ceru](../../examples/generic_functions.ceru) | Aggregation, string-array replacement, u64/f64, products, sums, nested arrays |
| [generic_evaluation_order.ceru](../../examples/generic_evaluation_order.ceru) | Left-to-right arguments, type/length forwarding, short-circuiting |
| [modules/generic_functions.ceru](../../examples/modules/generic_functions.ceru) | Public functions/types/constants and private implementation sizes |
| [Observation fixture](../../tests/fixtures/observation/generic-functions/source.ceru) | IR, bytecode, C, LLVM, QBE, WAT, and assembly from one source |

`cargo test --test generic_functions --test modules` checks semantics and diagnostics. Shared cases compare exact successful output bytes across routes and compare failure codes, source locations, and prior output.
